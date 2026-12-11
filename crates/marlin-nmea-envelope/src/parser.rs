//! Shared parser core used by every [`SentenceSource`](crate::SentenceSource)
//! implementation in this crate.
//!
//! Given a byte slice that holds one frame or one scanned sentence
//! (terminator stripped by the caller), [`parse_sentence`] extracts the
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

use crate::{EnvelopeError, RawSentence, TagBlock};

/// Parse one complete framed sentence.
///
/// The input must:
///
/// - begin with `$` or `!`, after any TAG blocks;
/// - contain `*` followed by two ASCII hex digits;
/// - have any terminator (`\r\n`, `\n`, `\r`) already stripped by the
///   caller.
///
/// Bytes beyond the second checksum digit are tolerated but ignored; the
/// returned [`RawSentence::raw`] is the exact byte range that was consumed.
pub(crate) fn parse_sentence(input: &[u8]) -> Result<RawSentence<'_>, EnvelopeError> {
    let (tag_block, remainder) = extract_last_tag_block(input)?;

    let (after_start, start_delimiter) = start_delim(remainder).map_err(|_| {
        if tag_block.is_none() || remainder.is_empty() {
            // No sentence here: junk, nothing at all, or TAG blocks alone,
            // which are valid without one.
            EnvelopeError::MissingStartDelimiter
        } else {
            // Something other than a sentence follows the TAG blocks.
            EnvelopeError::MalformedTagBlock
        }
    })?;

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

    let BodyParts {
        talker,
        sentence_type,
        fields,
    } = split_body(body, start_delimiter)?;

    // raw = from the start delimiter through the last hex digit, within
    // `remainder` (i.e. excluding any TAG block prefix).
    let raw_len = body.len().saturating_add(4);
    let raw = remainder.get(..raw_len).unwrap_or(remainder);

    Ok(RawSentence {
        tag_block,
        raw,
        start_delimiter,
        talker,
        sentence_type,
        fields,
        checksum_ok: true,
    })
}

/// Whether `input` is one or more well-formed TAG blocks and nothing else.
///
/// NMEA 0183 allows a TAG block with no sentence after it, so such input
/// is valid and holds no sentence. Any terminator must already be
/// stripped by the caller.
pub(crate) fn holds_only_tag_blocks(input: &[u8]) -> bool {
    matches!(last_tag_block(input), Ok(Some((parts, _))) if parts.remainder.is_empty())
}

/// Peel the NMEA 4.10 TAG blocks (`\content*hh\`) off the front of
/// `input`, if any. Returns the last of them and the input after it,
/// which is where the sentence's `$` or `!` belongs.
///
/// NMEA 0183 allows several TAG blocks before one sentence. A sentence
/// carries one here, the last, which is the one `Streaming` yields it
/// with; the others are skipped, and only their structure is checked.
///
/// Per ADR-0006, a TAG block with a mismatched checksum is **not**
/// rejected: the content is kept, [`TagBlock::checksum_ok`] is `false`,
/// and a `tracing::debug!` event is emitted when the `tracing` feature is
/// enabled. Only structurally malformed TAG blocks (unterminated, missing
/// `*`, or a checksum that is not two hex digits) produce
/// [`EnvelopeError::MalformedTagBlock`], wherever they stand among the
/// TAG blocks.
fn extract_last_tag_block(input: &[u8]) -> Result<(Option<TagBlock<'_>>, &[u8]), EnvelopeError> {
    // `before` is read only by the tracing event.
    #[cfg_attr(not(feature = "tracing"), allow(unused_variables))]
    let Some((parts, before)) = last_tag_block(input)?
    else {
        return Ok((None, input));
    };
    #[cfg(feature = "tracing")]
    if before > 0 {
        tracing::debug!(
            tag_blocks = before,
            "skipped the TAG blocks before the last one"
        );
    }

    let expected = decode_hex_byte(parts.checksum_digits);
    let computed = parts.content.iter().fold(0u8, |acc, &b| acc ^ b);
    let checksum_ok = expected == computed;
    #[cfg(feature = "tracing")]
    if !checksum_ok {
        tracing::debug!(expected, computed, "TAG block checksum mismatch");
    }

    Ok((
        Some(TagBlock {
            content: parts.content,
            checksum_ok,
        }),
        parts.remainder,
    ))
}

/// The last of the TAG blocks at the front of `input`, and how many stand
/// before it. Structure only: no checksum is judged and nothing is
/// reported through `tracing`. `None` when `input` does not open with a
/// TAG block; [`EnvelopeError::MalformedTagBlock`] when any of them is
/// malformed.
fn last_tag_block(input: &[u8]) -> Result<Option<(TagBlockParts<'_>, usize)>, EnvelopeError> {
    let Some(mut parts) = split_tag_block(input)? else {
        return Ok(None);
    };
    let mut before = 0usize;
    while let Some(next) = split_tag_block(parts.remainder)? {
        parts = next;
        before = before.saturating_add(1);
    }
    Ok(Some((parts, before)))
}

/// The pieces of a structurally sound TAG block at the front of an input.
struct TagBlockParts<'a> {
    /// The bytes between the opening `\` and the `*`.
    content: &'a [u8],
    /// The two hex digits after the `*`.
    checksum_digits: &'a [u8],
    /// The input after the closing `\`.
    remainder: &'a [u8],
}

/// Split a TAG block (`\content*hh\`) off the front of `input`, checking
/// its structure only. `None` when `input` does not open with `\`;
/// [`EnvelopeError::MalformedTagBlock`] when the TAG block is
/// unterminated, has no `*`, or does not end in two hex digits. Whether
/// the checksum matches is left to [`extract_last_tag_block`], so this reports
/// nothing through `tracing`.
fn split_tag_block(input: &[u8]) -> Result<Option<TagBlockParts<'_>>, EnvelopeError> {
    if input.first() != Some(&b'\\') {
        return Ok(None);
    }

    let after_open = input.get(1..).unwrap_or(&[]);
    let close_off = after_open
        .iter()
        .position(|&b| b == b'\\')
        .ok_or(EnvelopeError::MalformedTagBlock)?;
    let tag_content = after_open.get(..close_off).unwrap_or(&[]);

    let star_off = tag_content
        .iter()
        .position(|&b| b == b'*')
        .ok_or(EnvelopeError::MalformedTagBlock)?;
    let content = tag_content.get(..star_off).unwrap_or(&[]);
    let checksum_digits = tag_content.get(star_off.saturating_add(1)..).unwrap_or(&[]);

    if checksum_digits.len() != 2 || !checksum_digits.iter().all(u8::is_ascii_hexdigit) {
        return Err(EnvelopeError::MalformedTagBlock);
    }

    // Absolute position of the closing `\` in `input` is 1 + close_off;
    // the remainder begins one byte past that: a sentence, another TAG
    // block, junk, or nothing.
    let remainder = input.get(close_off.saturating_add(2)..).unwrap_or(&[]);
    Ok(Some(TagBlockParts {
        content,
        checksum_digits,
        remainder,
    }))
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
/// checksum, `split_tag_block` for a TAG block's), so this function is
/// infallible.
fn decode_hex_byte(hex: &[u8]) -> u8 {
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
/// standardised talker/type split:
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
/// `OneShot` and `parse` can call it before handing a slice to
/// [`parse_sentence`].
pub(crate) fn strip_terminator(s: &[u8]) -> &[u8] {
    if s.ends_with(b"\r\n") {
        s.get(..s.len().saturating_sub(2)).unwrap_or(s)
    } else if s.ends_with(b"\n") || s.ends_with(b"\r") {
        s.get(..s.len().saturating_sub(1)).unwrap_or(s)
    } else {
        s
    }
}
