//! Shared parser core used by every [`SentenceSource`](crate::SentenceSource)
//! implementation in this crate.
//!
//! Given a byte slice that holds one frame or one scanned line
//! (terminator stripped by the caller), [`parse_line`] extracts the
//! envelope fields and verifies the XOR checksum. It performs no buffer
//! management and no boundary detection — those are the responsibility of
//! `OneShot` and `Streaming`.
//!
//! Uses `nom` complete combinators for the structural pieces and direct
//! byte operations for the one-pass XOR and field split. The
//! `nom::*::streaming` variants are intentionally avoided: the slice is
//! all there is. `Streaming` finds the sentence boundaries first, and a
//! frame from `OneShot` or `parse` ends where the caller says, so a
//! sentence that is cut short is an error here, never `Err::Incomplete`.

use alloc::vec::Vec;

use nom::{
    branch::alt,
    bytes::complete::{tag, take_till, take_while_m_n},
    IResult, Parser,
};

use crate::{tag_block::split_run, ChecksumPolicy, EnvelopeError, Line, RawSentence, TagBlocks};

/// What [`line_after_run`] makes of a sentence that has no `*`.
#[derive(Debug, Clone, Copy)]
enum NoChecksum {
    /// A fault, [`EnvelopeError::MissingChecksumDelimiter`]: the
    /// checksum is required.
    Fault,
    /// The sentence, which ends at the first line end of the input or
    /// with the input.
    FirstLine,
    /// The sentence, when it is all of the input: bytes that a source
    /// yielded once end where it ended them, so they hold no line end.
    /// With a line end in the input, a fault as under `Fault`.
    WholeInput,
}

impl From<ChecksumPolicy> for NoChecksum {
    fn from(policy: ChecksumPolicy) -> Self {
        match policy {
            ChecksumPolicy::Required => Self::Fault,
            ChecksumPolicy::Optional => Self::FirstLine,
        }
    }
}

/// Parse one line: a sentence with its TAG block run, or a lone TAG block
/// run.
///
/// The input must:
///
/// - begin with a backslash, `$` or `!`;
/// - after any TAG blocks, hold nothing, or a sentence: `$` or `!`, then
///   `*` followed by two ASCII hex digits. Under
///   [`ChecksumPolicy::Optional`] a sentence may have no `*`, and then
///   ends at the first line end of the input, or with the input;
/// - have any terminator (`\r\n`, `\n`, `\r`) already stripped by the
///   caller.
///
/// Bytes beyond the second checksum digit are tolerated but ignored; the
/// returned [`RawSentence::raw`] is the exact byte range that was consumed.
///
/// Per ADR-0006, a TAG block with a mismatched checksum is **not**
/// rejected. Only a malformed TAG block (no `*`, or a checksum that is
/// not two hex digits) or an unclosed one produces
/// [`EnvelopeError::MalformedTagBlock`], wherever it stands in the run.
pub(crate) fn parse_line(input: &[u8], policy: ChecksumPolicy) -> Result<Line<'_>, EnvelopeError> {
    let (tag_blocks, remainder) = split_run(input)?;
    trace_checksum_mismatches(tag_blocks);
    line_after_run(tag_blocks, remainder, policy.into())
}

/// Parse one line as [`parse_line`] does, with no report of a TAG block
/// checksum that mismatched: for bytes that were parsed once already.
///
/// The bytes are a line as a source yielded it, under either checksum
/// policy, so a sentence with no `*` and no line end in it is read as
/// one with no checksum. A line end with no `*` after it is in no line
/// that a source yields, and is the fault it was.
pub(crate) fn read_line(input: &[u8]) -> Result<Line<'_>, EnvelopeError> {
    let (tag_blocks, remainder) = split_run(input)?;
    line_after_run(tag_blocks, remainder, NoChecksum::WholeInput)
}

/// Parse one complete framed sentence, as [`parse_line`] does.
///
/// A lone TAG block run is valid and holds no sentence, so it is
/// [`EnvelopeError::MissingStartDelimiter`] here.
pub(crate) fn parse_sentence(
    input: &[u8],
    policy: ChecksumPolicy,
) -> Result<RawSentence<'_>, EnvelopeError> {
    match parse_line(input, policy)? {
        Line::Sentence(sentence) => Ok(sentence),
        Line::TagBlocks(_) => Err(EnvelopeError::MissingStartDelimiter),
    }
}

/// Whether `input` is one or more well-formed TAG blocks and nothing else.
///
/// NMEA 0183 allows a TAG block with no sentence after it, so such input
/// is valid and holds no sentence. Any terminator must already be
/// stripped by the caller.
pub(crate) fn holds_only_tag_blocks(input: &[u8]) -> bool {
    matches!(split_run(input), Ok((run, [])) if !run.is_empty())
}

/// The line that `tag_blocks` and the input after them make: the
/// sentence in `remainder`, or the lone TAG block run when nothing
/// follows it.
fn line_after_run<'a>(
    tag_blocks: TagBlocks<'a>,
    remainder: &'a [u8],
    no_checksum: NoChecksum,
) -> Result<Line<'a>, EnvelopeError> {
    if remainder.is_empty() && !tag_blocks.is_empty() {
        return Ok(Line::TagBlocks(tag_blocks));
    }

    let (after_start, start_delimiter) = start_delim(remainder).map_err(|_| {
        if tag_blocks.is_empty() {
            // No sentence here: junk, or nothing at all.
            EnvelopeError::MissingStartDelimiter
        } else {
            // Something other than a sentence follows the TAG blocks.
            EnvelopeError::MalformedTagBlock
        }
    })?;

    // The body of a sentence with no checksum, where that is no fault.
    // A `*` in it makes it a sentence with a checksum, read as any other.
    let first_line = first_line(after_start);
    let unchecked_body = match no_checksum {
        NoChecksum::Fault => None,
        NoChecksum::FirstLine => Some(first_line),
        NoChecksum::WholeInput => (first_line.len() == after_start.len()).then_some(first_line),
    }
    .filter(|body| !body.contains(&b'*'));

    // `checksum_len` counts the `*` and the two hex digits, when the
    // sentence has them.
    let (body, checksum_len) = if let Some(body) = unchecked_body {
        (body, 0usize)
    } else {
        let (after_body, body) =
            body_up_to_star(after_start).map_err(|_| EnvelopeError::MissingChecksumDelimiter)?;

        // `body_up_to_star` already confirmed the next byte is `*`, so any
        // failure here is a hex-digit problem (wrong characters or too few).
        let (_rest, hex) =
            star_then_hex(after_body).map_err(|_| EnvelopeError::InvalidChecksumDigits)?;

        let expected = decode_hex_byte(hex);
        let found = body.iter().fold(0u8, |acc, &b| acc ^ b);
        if expected != found {
            return Err(EnvelopeError::ChecksumMismatch { expected, found });
        }
        (body, 3usize)
    };

    let BodyParts {
        talker,
        sentence_type,
        fields,
    } = split_body(body, start_delimiter)?;

    // raw = from the start delimiter through the last hex digit, or
    // through the body when there is no checksum, within `remainder`
    // (i.e. excluding the TAG block run).
    let raw_len = body.len().saturating_add(1).saturating_add(checksum_len);
    let raw = remainder.get(..raw_len).unwrap_or(remainder);

    Ok(Line::Sentence(RawSentence {
        tag_blocks,
        raw,
        start_delimiter,
        talker,
        sentence_type,
        fields,
        checksum_ok: unchecked_body.is_none(),
    }))
}

/// `input` up to its first CR or LF, or all of it when it has none.
fn first_line(input: &[u8]) -> &[u8] {
    let end = input
        .iter()
        .position(|&b| matches!(b, b'\r' | b'\n'))
        .unwrap_or(input.len());
    input.get(..end).unwrap_or(input)
}

/// Report each TAG block of the run whose checksum mismatched. Per
/// ADR-0006 a mismatch rejects nothing: the TAG block is kept and its
/// [`TagBlock::checksum_ok`](crate::TagBlock::checksum_ok) is `false`.
#[cfg_attr(not(feature = "tracing"), allow(unused_variables))]
fn trace_checksum_mismatches(tag_blocks: TagBlocks<'_>) {
    #[cfg(feature = "tracing")]
    for tag_block in tag_blocks.iter().filter(|t| !t.checksum_ok) {
        tracing::debug!(
            content_len = tag_block.content.len(),
            "TAG block checksum mismatch"
        );
    }
}

fn start_delim(i: &[u8]) -> IResult<&[u8], u8> {
    let (rest, matched) = alt((tag("$".as_bytes()), tag("!".as_bytes()))).parse(i)?;
    Ok((rest, matched.first().copied().unwrap_or(0)))
}

fn body_up_to_star(i: &[u8]) -> IResult<&[u8], &[u8]> {
    let (rest, body) = take_till(|b: u8| b == b'*').parse(i)?;
    // take_till matches even when the terminator byte never appears; in
    // that case the parser "succeeded" but no '*' follows. Reject that
    // case by requiring '*' as the next byte.
    if rest.first() != Some(&b'*') {
        return Err(nom::Err::Error(nom::error::Error::new(
            rest,
            nom::error::ErrorKind::Char,
        )));
    }
    Ok((rest, body))
}

fn star_then_hex(i: &[u8]) -> IResult<&[u8], &[u8]> {
    let (rest, _) = tag("*".as_bytes()).parse(i)?;
    take_while_m_n(2usize, 2usize, |b: u8| b.is_ascii_hexdigit()).parse(rest)
}

/// Decode two ASCII hex digits to a byte. Input is guaranteed length 2 and
/// pre-validated as hex by the caller (the nom parser for a sentence's
/// checksum, the TAG block splitter for a TAG block's), so this function
/// is infallible.
pub(crate) fn decode_hex_byte(hex: &[u8]) -> u8 {
    let hi = decode_nibble(hex.first().copied().unwrap_or(0));
    let lo = decode_nibble(hex.get(1).copied().unwrap_or(0));
    (hi << 4) | lo
}

fn decode_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => 10 + (b - b'a'),
        b'A'..=b'F' => 10 + (b - b'A'),
        // Unreachable: caller pre-validates via `is_ascii_hexdigit`. A wrong
        // byte here would silently decode as 0 rather than panic, preserving
        // the panic-free contract.
        _ => 0,
    }
}

struct BodyParts<'a> {
    talker: Option<[u8; 2]>,
    sentence_type: &'a str,
    fields: Vec<&'a [u8]>,
}

/// Split a validated body into talker, `sentence_type`, and fields.
///
/// For a standard sentence body like `GPGGA,a,b,c` (start delimiter `$`):
/// - `talker` = `Some(*b"GP")`
/// - `sentence_type` = `"GGA"`
/// - `fields` = `["a", "b", "c"]`
///
/// For a proprietary sentence body like `PSXN,23,...` (start delimiter `$`),
/// where NMEA reserves `$P…` for manufacturer-specific formats with no
/// standardized talker/type split:
/// - `talker` = `None`
/// - `sentence_type` = `"PSXN"` (the full address including `P`)
/// - `fields` = `["23", ...]`
///
/// Encapsulation sentences (`!…`) are always standard, never proprietary.
///
/// Empty fields between commas are preserved as empty slices.
fn split_body(body: &[u8], start_delimiter: u8) -> Result<BodyParts<'_>, EnvelopeError> {
    // Locate the end of the address (first comma, or end of body).
    let comma_pos = body.iter().position(|&b| b == b',');
    let address_end = comma_pos.unwrap_or(body.len());
    let address = body.get(..address_end).unwrap_or(&[]);

    // Proprietary marker: `$P…` with at least one more byte after the `P`.
    // `!P…` is not a thing in NMEA — encapsulation sentences never use the
    // proprietary namespace.
    let is_proprietary =
        start_delimiter == b'$' && address.first() == Some(&b'P') && address.len() >= 2;

    let (talker, type_bytes) = if is_proprietary {
        (None, address)
    } else {
        let slice = address.get(..2).ok_or(EnvelopeError::TalkerTooShort)?;
        let mut arr = [0u8; 2];
        arr.copy_from_slice(slice);
        let type_bytes = address.get(2..).unwrap_or(&[]);
        (Some(arr), type_bytes)
    };

    let sentence_type =
        core::str::from_utf8(type_bytes).map_err(|_| EnvelopeError::InvalidUtf8InSentenceType)?;

    let fields: Vec<&[u8]> = if comma_pos.is_some() {
        let fields_bytes = body.get(address_end.saturating_add(1)..).unwrap_or(&[]);
        fields_bytes.split(|&b| b == b',').collect()
    } else {
        Vec::new()
    };

    Ok(BodyParts {
        talker,
        sentence_type,
        fields,
    })
}

/// Strip a single trailing terminator sequence, if any.
///
/// Recognizes `\r\n`, `\n`, and `\r`. Returns the input unchanged if no
/// terminator is present. This is exposed at crate-internal scope so that
/// `OneShot`, `parse` and `parse_line` can call it before handing a slice
/// to [`parse_line`] or [`parse_sentence`].
pub(crate) fn strip_terminator(s: &[u8]) -> &[u8] {
    if s.ends_with(b"\r\n") {
        s.get(..s.len().saturating_sub(2)).unwrap_or(s)
    } else if s.ends_with(b"\n") || s.ends_with(b"\r") {
        s.get(..s.len().saturating_sub(1)).unwrap_or(s)
    } else {
        s
    }
}
