//! The TAG blocks of a line: one TAG block, and the TAG block run.

use crate::{parser::decode_hex_byte, EnvelopeError, EnvelopeGroupError, Grouping};

/// One NMEA 4.10 TAG block, borrowed from the same buffer as the
/// [`TagBlocks`] that yields it.
///
/// A [`TagBlocks`] is the only source of one. A caller that holds an
/// owned copy of a sentence keeps the bytes of its run and reads them
/// again with [`TagBlocks::parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct TagBlock<'a> {
    /// The bytes between the opening backslash and the `*` of the TAG
    /// block's checksum, exclusive of both. Empty for `\*00\`, a TAG
    /// block with no fields.
    pub content: &'a [u8],

    /// Whether the XOR of [`content`](Self::content) equals the TAG
    /// block's `*hh`. A mismatch never rejects the sentence (ADR-0006);
    /// a caller that wants to drop or count such sentences reads this.
    /// Each TAG block of a TAG block run is judged on its own.
    pub checksum_ok: bool,
}

impl<'a> TagBlock<'a> {
    /// The fields of the TAG block as `(code, value)` pairs, in the order
    /// sent: `s:r1,c:5` yields `(b"s", b"r1")` and `(b"c", b"5")`.
    ///
    /// The code is what precedes the first `:` of a comma-separated entry
    /// and the value is everything after it. An entry without a `:` is
    /// skipped. Nothing is validated, and the fields are read whether or
    /// not [`checksum_ok`](Self::checksum_ok) holds.
    pub fn fields(&self) -> impl Iterator<Item = (&'a [u8], &'a [u8])> {
        self.content.split(|&b| b == b',').filter_map(|entry| {
            let colon = entry.iter().position(|&b| b == b':')?;
            let code = entry.get(..colon)?;
            let value = entry.get(colon.saturating_add(1)..)?;
            Some((code, value))
        })
    }

    /// The source identification, the value of the `s:` field as sent.
    /// `None` if the TAG block has no `s:` field; the last one if it has
    /// several. IEC 61162-450 (edition 1.1, 7.2.3.1) rules that the last
    /// value is used when a code that expects one value is given more
    /// than once. NMEA 0183 4.10 (7.9.6) allows one `s:` in a TAG block,
    /// so a second one is non-conforming input: it is read, not rejected.
    #[must_use]
    pub fn source(&self) -> Option<&'a [u8]> {
        self.field(b"s")
    }

    /// The UNIX time, the value of the `c:` field as sent. Senders write
    /// it in seconds or in milliseconds and the TAG block does not say
    /// which, so the number is returned as it is.
    ///
    /// `None` if the TAG block has no `c:` field, or if the last one is
    /// not one or more ASCII digits that fit a `u64`: an earlier `c:`
    /// does not stand in for it.
    #[must_use]
    pub fn unix_time(&self) -> Option<u64> {
        whole_number(self.field(b"c")?)
    }

    /// Where the line stands in its TAG block group: the value of the
    /// `g:` field. `Ok(None)` if the TAG block has no `g:` field; the
    /// last one if it has several, as [`source`](Self::source) reads
    /// `s:`.
    ///
    /// NMEA 0183 4.10 (7.9.3) puts `g:` first in its TAG block. It is
    /// read wherever it stands, and whether or not
    /// [`checksum_ok`](Self::checksum_ok) holds. The code is matched as
    /// sent, as [`fields`](Self::fields) yields it: `G:` is another
    /// field.
    ///
    /// # Errors
    ///
    /// [`EnvelopeGroupError::InvalidGrouping`] when the last `g:` field
    /// does not read: an earlier `g:` does not stand in for it.
    pub fn grouping(&self) -> Result<Option<Grouping>, EnvelopeGroupError> {
        self.field(b"g").map(Grouping::parse).transpose()
    }

    /// The value of the last field with this code; [`source`](Self::source)
    /// says why the last.
    fn field(&self, code: &[u8]) -> Option<&'a [u8]> {
        last_value(self.fields(), code)
    }
}

/// A TAG block run: the TAG blocks that stood one after another before a
/// sentence, or with no sentence after them. Borrowed from the buffer
/// they were read from, and empty for a sentence that had none.
///
/// NMEA 0183 4.10 (7.4.3) allows several TAG blocks before one sentence,
/// and a process that relays a sentence adds its own after the last one,
/// directly before the sentence (7.8). So the first TAG block of a run
/// is the oldest and the last is the nearest hop.
///
/// Every TAG block in a run is well-formed, `\content*hh\`. Whether its
/// checksum matched is [`TagBlock::checksum_ok`]; a mismatch never
/// rejects anything (ADR-0006).
///
/// A parser is the usual source of one; [`TagBlocks::parse`] reads one
/// from bytes held elsewhere.
///
/// Two runs are equal when they were sent as the same bytes: the `*hh`
/// of each TAG block counts, in the case it was sent in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TagBlocks<'a> {
    /// The run as sent: empty, or well-formed TAG blocks back to back.
    /// Only [`split_run`] builds one, so the iterator never meets a
    /// malformed TAG block.
    run: &'a [u8],
}

impl<'a> TagBlocks<'a> {
    /// Read a TAG block run from `bytes`, which hold the TAG blocks and
    /// nothing else: `\g:1-2-7*hh\\s:r1*hh\`. Empty input is an empty
    /// run.
    ///
    /// # Errors
    ///
    /// [`EnvelopeError::MalformedTagBlock`] when a TAG block is not
    /// `\content*hh\`, or when anything stands before, between or after
    /// the TAG blocks. A checksum that does not match is not an error.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, EnvelopeError> {
        match split_run(bytes)? {
            (run, []) => Ok(run),
            _ => Err(EnvelopeError::MalformedTagBlock),
        }
    }

    /// The TAG blocks in the order sent. The iterator can be walked from
    /// either end.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = TagBlock<'a>> {
        Blocks { rest: self.run }
    }

    /// The first TAG block sent, the oldest of a relayed sentence. `None`
    /// for an empty run.
    #[must_use]
    pub fn first(&self) -> Option<TagBlock<'a>> {
        self.iter().next()
    }

    /// The last TAG block sent, the one nearest the sentence. `None` for
    /// an empty run.
    #[must_use]
    pub fn last(&self) -> Option<TagBlock<'a>> {
        self.iter().next_back()
    }

    /// How many TAG blocks the run holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    /// Whether the run holds no TAG block, as that of a sentence sent
    /// without one does.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.run.is_empty()
    }

    /// The run as sent, from its first backslash to its last, with every
    /// `*hh`. Empty for an empty run.
    #[must_use]
    pub fn as_bytes(&self) -> &'a [u8] {
        self.run
    }

    /// The fields of every TAG block of the run as `(code, value)` pairs,
    /// in the order sent. See [`TagBlock::fields`] for how one TAG block
    /// is read.
    pub fn fields(&self) -> impl Iterator<Item = (&'a [u8], &'a [u8])> {
        self.iter().flat_map(|tag_block| tag_block.fields())
    }

    /// The source identification, the value of the last `s:` field of the
    /// run as sent, whatever its form. `None` if no TAG block of the run
    /// has one.
    ///
    /// When the run gives `s:` more than once, in one TAG block or in
    /// several, this is the last, by the rule [`TagBlock::source`] cites.
    /// A relay adds its TAG block last, so on a relayed sentence this is
    /// the relay's own source. The receiver that heard the message is
    /// read from the first TAG block:
    /// `run.first().and_then(|tag_block| tag_block.source())`.
    #[must_use]
    pub fn source(&self) -> Option<&'a [u8]> {
        last_value(self.fields(), b"s")
    }

    /// The UNIX time, the value of the last `c:` field of the run, in
    /// seconds or in milliseconds as [`TagBlock::unix_time`] explains.
    ///
    /// `None` if no TAG block of the run has a `c:` field, or if the last
    /// one of the run is not one or more ASCII digits that fit a `u64`:
    /// an earlier `c:` does not stand in for it.
    #[must_use]
    pub fn unix_time(&self) -> Option<u64> {
        whole_number(last_value(self.fields(), b"c")?)
    }

    /// Where the line stands in its TAG block group: the value of the
    /// last `g:` field of the run. `Ok(None)` if no TAG block of the run
    /// has one, as for a line that belongs to no group.
    ///
    /// A process that relays a line adds its TAG block last, so a `g:`
    /// it adds is the one read; [`TagBlock::grouping`] reads the `g:`
    /// of one TAG block.
    ///
    /// # Errors
    ///
    /// [`EnvelopeGroupError::InvalidGrouping`] when the last `g:` field
    /// of the run does not read: an earlier `g:` does not stand in for
    /// it.
    pub fn grouping(&self) -> Result<Option<Grouping>, EnvelopeGroupError> {
        last_value(self.fields(), b"g")
            .map(Grouping::parse)
            .transpose()
    }

    /// Whether the checksum of every TAG block of the run matched. It
    /// holds for an empty run.
    ///
    /// NMEA 0183 4.10 (7.5) rules that a line is in error when the
    /// checksum of any of its TAG blocks fails. The envelope yields the
    /// line all the same (ADR-0006); a caller that follows the rule drops
    /// a line for which this is `false`.
    #[must_use]
    pub fn checksums_ok(&self) -> bool {
        self.iter().all(|tag_block| tag_block.checksum_ok)
    }
}

/// The TAG blocks of a run not yet yielded, front and back.
struct Blocks<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Blocks<'a> {
    type Item = TagBlock<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let (tag_block, rest) = split_front(self.rest).ok().flatten()?;
        self.rest = rest;
        Some(tag_block)
    }
}

impl DoubleEndedIterator for Blocks<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        // No backslash stands inside a TAG block, so the one before the
        // closing backslash opens the last TAG block.
        let before_close = self.rest.strip_suffix(b"\\")?;
        let open = before_close.iter().rposition(|&b| b == b'\\')?;
        let inside = before_close.get(open.saturating_add(1)..)?;
        let tag_block = read_inside(inside).ok()?;
        self.rest = before_close.get(..open)?;
        Some(tag_block)
    }
}

/// Split the TAG block run off the front of `input`: the run, which is
/// empty when `input` does not open with a backslash, and the input
/// after it, which is where a sentence's `$` or `!` belongs.
///
/// [`EnvelopeError::MalformedTagBlock`] when any TAG block of the run is
/// unclosed, has no `*`, or does not end in two hex digits. No
/// checksum is judged here.
pub(crate) fn split_run(input: &[u8]) -> Result<(TagBlocks<'_>, &[u8]), EnvelopeError> {
    let mut rest = input;
    while let Some((_, after)) = split_front(rest)? {
        rest = after;
    }
    let run_len = input.len().saturating_sub(rest.len());
    let run = input.get(..run_len).unwrap_or(&[]);
    Ok((TagBlocks { run }, rest))
}

/// `digits` as a number, when they are one or more ASCII digits that fit
/// a `u64`.
pub(crate) fn whole_number(digits: &[u8]) -> Option<u64> {
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0u64, |acc, &b| {
        if !b.is_ascii_digit() {
            return None;
        }
        acc.checked_mul(10)?.checked_add(u64::from(b - b'0'))
    })
}

/// Split one TAG block (`\content*hh\`) off the front of `input`: the
/// TAG block and the input after its closing backslash. `None` when
/// `input` does not open with a backslash.
fn split_front(input: &[u8]) -> Result<Option<(TagBlock<'_>, &[u8])>, EnvelopeError> {
    let Some(after_open) = input.strip_prefix(b"\\") else {
        return Ok(None);
    };
    let close = after_open
        .iter()
        .position(|&b| b == b'\\')
        .ok_or(EnvelopeError::MalformedTagBlock)?;
    let inside = after_open.get(..close).unwrap_or(&[]);
    let rest = after_open.get(close.saturating_add(1)..).unwrap_or(&[]);
    Ok(Some((read_inside(inside)?, rest)))
}

/// Read what stands between the two backslashes of a TAG block,
/// `content*hh`. The first `*` opens the checksum.
fn read_inside(inside: &[u8]) -> Result<TagBlock<'_>, EnvelopeError> {
    let star = inside
        .iter()
        .position(|&b| b == b'*')
        .ok_or(EnvelopeError::MalformedTagBlock)?;
    let content = inside.get(..star).unwrap_or(&[]);
    let digits = inside.get(star.saturating_add(1)..).unwrap_or(&[]);
    if digits.len() != 2 || !digits.iter().all(u8::is_ascii_hexdigit) {
        return Err(EnvelopeError::MalformedTagBlock);
    }
    let computed = content.iter().fold(0u8, |acc, &b| acc ^ b);
    Ok(TagBlock {
        content,
        checksum_ok: decode_hex_byte(digits) == computed,
    })
}

/// The value of the last of `fields` with this code.
pub(crate) fn last_value<'a>(
    fields: impl Iterator<Item = (&'a [u8], &'a [u8])>,
    code: &[u8],
) -> Option<&'a [u8]> {
    fields
        .filter_map(|(found, value)| (found == code).then_some(value))
        .last()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use alloc::vec::Vec;

    use super::TagBlocks;
    use crate::{
        parse,
        testing::{
            build_sentence, build_with_bad_tag_checksum, build_with_tag, closed_tag_block,
            closed_tag_block_with_bad_checksum, concat, unclosed_tag_block, MALFORMED_TAG_BLOCKS,
        },
        EnvelopeError,
    };

    #[test]
    fn tag_block_with_a_matching_checksum_reports_it_ok() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.content, b"c:1577836800");
        assert!(tag_block.checksum_ok);
    }

    #[test]
    fn tag_block_with_a_mismatched_checksum_is_kept_and_reports_it() {
        let bytes = build_with_bad_tag_checksum(b"c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.content, b"c:1577836800");
        assert!(!tag_block.checksum_ok);
    }

    #[test]
    fn source_reads_the_s_field_among_others() {
        let bytes = build_with_tag(b"g:1-2-73874,s:r003669959,c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.source(), Some(b"r003669959".as_slice()));
    }

    #[test]
    fn source_is_none_without_an_s_field() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.source(), None);
    }

    #[test]
    fn source_is_empty_when_the_s_field_has_no_value() {
        let bytes = build_with_tag(b"s:,c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.source(), Some(b"".as_slice()));
    }

    #[test]
    fn unix_time_reads_the_c_field_as_sent() {
        for (content, expected) in [
            (b"s:r1,c:1577836800".as_slice(), 1_577_836_800_u64),
            (b"c:1577836800123", 1_577_836_800_123),
            (b"c:0", 0),
            (b"c:18446744073709551615", u64::MAX),
        ] {
            let bytes = build_with_tag(content, b"GPGGA,1");

            let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

            assert_eq!(tag_block.unix_time(), Some(expected));
        }
    }

    #[test]
    fn unix_time_is_none_when_c_is_absent_or_not_a_whole_number() {
        for content in [
            b"s:r1".as_slice(),
            b"c:",
            b"c:12a4",
            b"c:+1577836800",
            b"c:-1",
            b"c:1577836800.5",
            b"c: 1577836800",
            b"c:18446744073709551616",
        ] {
            let bytes = build_with_tag(content, b"GPGGA,1");

            let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

            assert_eq!(tag_block.unix_time(), None, "content {content:?}");
        }
    }

    #[test]
    fn fields_yields_each_code_and_value_in_order() {
        let bytes = build_with_tag(b"s:r1,nocolon,t:a:b,,c:5,x:", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        let fields: Vec<(&[u8], &[u8])> = tag_block.fields().collect();
        assert_eq!(
            fields,
            [
                (b"s".as_slice(), b"r1".as_slice()),
                (b"t", b"a:b"),
                (b"c", b"5"),
                (b"x", b""),
            ]
        );
    }

    #[test]
    fn a_repeated_code_reads_as_its_last_occurrence() {
        let bytes = build_with_tag(b"s:first,c:1,s:second,c:2", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.source(), Some(b"second".as_slice()));
        assert_eq!(tag_block.unix_time(), Some(2));
    }

    #[test]
    fn an_unreadable_last_c_field_is_not_replaced_by_an_earlier_one() {
        let bytes = build_with_tag(b"c:1577836800,c:later", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.unix_time(), None);
    }

    // -----------------------------------------------------------------
    // A TAG block run
    // -----------------------------------------------------------------

    #[test]
    fn a_run_yields_its_tag_blocks_from_either_end() {
        let bytes = concat(&[
            &closed_tag_block(b"g:1-1-7"),
            &closed_tag_block(b"c:1577836800"),
            &closed_tag_block(b"s:relay"),
        ]);

        let run = TagBlocks::parse(&bytes).unwrap();

        let forward: Vec<&[u8]> = run.iter().map(|t| t.content).collect();
        assert_eq!(
            forward,
            [b"g:1-1-7".as_slice(), b"c:1577836800", b"s:relay"]
        );
        let backward: Vec<&[u8]> = run.iter().rev().map(|t| t.content).collect();
        assert_eq!(
            backward,
            [b"s:relay".as_slice(), b"c:1577836800", b"g:1-1-7"]
        );
        assert_eq!(run.first().unwrap().content, b"g:1-1-7");
        assert_eq!(run.last().unwrap().content, b"s:relay");
        assert_eq!(run.len(), 3);
        assert!(!run.is_empty());
    }

    #[test]
    fn a_run_walked_from_both_ends_yields_each_tag_block_once() {
        let bytes = concat(&[
            &closed_tag_block(b"g:1-1-7"),
            &closed_tag_block(b"c:1577836800"),
            &closed_tag_block(b"s:relay"),
        ]);
        let run = TagBlocks::parse(&bytes).unwrap();

        let mut tag_blocks = run.iter();

        assert_eq!(tag_blocks.next().unwrap().content, b"g:1-1-7");
        assert_eq!(tag_blocks.next_back().unwrap().content, b"s:relay");
        assert_eq!(tag_blocks.next_back().unwrap().content, b"c:1577836800");
        assert_eq!(tag_blocks.next(), None);
        assert_eq!(tag_blocks.next_back(), None);
    }

    #[test]
    fn an_empty_run_holds_no_tag_block() {
        let untagged = build_sentence(b"GPGGA,1");
        for run in [
            TagBlocks::parse(b"").unwrap(),
            TagBlocks::default(),
            parse(&untagged).unwrap().tag_blocks,
        ] {
            assert!(run.is_empty());
            assert_eq!(run.len(), 0);
            assert_eq!(run.first(), None);
            assert_eq!(run.last(), None);
            assert_eq!(run.iter().count(), 0);
            assert_eq!(run.as_bytes(), b"");
        }
    }

    #[test]
    fn as_bytes_is_the_run_as_sent() {
        // A checksum that mismatches and one in lowercase hex: neither can
        // be rebuilt from `content` and `checksum_ok`.
        let run_bytes = concat(&[
            &closed_tag_block_with_bad_checksum(b"c:1577836800"),
            b"\\s:relay*2a\\",
        ]);
        let line = concat(&[&run_bytes, &build_sentence(b"GPGGA,1")]);

        let run = parse(&line).unwrap().tag_blocks;

        assert_eq!(run.as_bytes(), run_bytes);
        assert_eq!(run.len(), 2);
    }

    #[test]
    fn parse_of_the_bytes_of_a_run_gives_the_run_back() {
        let line = concat(&[
            &closed_tag_block_with_bad_checksum(b"c:1577836800"),
            &build_with_tag(b"s:relay", b"GPGGA,1"),
        ]);
        let run = parse(&line).unwrap().tag_blocks;

        assert_eq!(TagBlocks::parse(run.as_bytes()), Ok(run));
    }

    #[test]
    fn runs_are_equal_when_sent_as_the_same_bytes() {
        // The checksum of `s:relay` is 0x2A, sent in either case.
        let upper = b"\\s:relay*2A\\";
        let lower = b"\\s:relay*2a\\";

        let sent_upper = TagBlocks::parse(upper).unwrap();
        let sent_lower = TagBlocks::parse(lower).unwrap();

        assert_eq!(sent_upper, TagBlocks::parse(upper).unwrap());
        assert_ne!(sent_upper, sent_lower);
        // What was read from the two is the same.
        assert_eq!(sent_upper.first(), sent_lower.first());
    }

    #[test]
    fn parse_refuses_a_malformed_tag_block_wherever_it_stands_in_the_run() {
        let good = closed_tag_block(b"c:1577836800");
        let unclosed = unclosed_tag_block(b"c:1");
        for malformed in MALFORMED_TAG_BLOCKS
            .iter()
            .copied()
            .chain([unclosed.as_slice()])
        {
            for bytes in [
                malformed.to_vec(),
                concat(&[&good, malformed]),
                concat(&[malformed, &good]),
            ] {
                assert_eq!(
                    TagBlocks::parse(&bytes),
                    Err(EnvelopeError::MalformedTagBlock),
                    "bytes {:?}",
                    core::str::from_utf8(&bytes)
                );
            }
        }
    }

    #[test]
    fn parse_refuses_anything_before_between_or_after_the_tag_blocks() {
        let good = closed_tag_block(b"c:1577836800");
        let sentence = build_sentence(b"GPGGA,1");
        for bytes in [
            concat(&[b"junk", &good]),
            concat(&[&good, b"junk", &good]),
            concat(&[&good, b"junk"]),
            concat(&[&good, b"\r\n"]),
            concat(&[&good, &sentence]),
            sentence.clone(),
        ] {
            assert_eq!(
                TagBlocks::parse(&bytes),
                Err(EnvelopeError::MalformedTagBlock),
                "bytes {:?}",
                core::str::from_utf8(&bytes)
            );
        }
    }

    #[test]
    fn fields_of_a_run_yields_the_pairs_of_every_tag_block_in_order() {
        let bytes = concat(&[
            &closed_tag_block(b"g:1-2-7,s:r1"),
            &closed_tag_block(b"nocolon"),
            &closed_tag_block(b"s:relay,c:5"),
        ]);

        let run = TagBlocks::parse(&bytes).unwrap();

        let fields: Vec<(&[u8], &[u8])> = run.fields().collect();
        assert_eq!(
            fields,
            [
                (b"g".as_slice(), b"1-2-7".as_slice()),
                (b"s", b"r1"),
                (b"s", b"relay"),
                (b"c", b"5"),
            ]
        );
    }

    #[test]
    fn source_and_unix_time_of_a_run_take_the_last_value_sent() {
        // A relay that adds only its own source: the time is in the TAG
        // block of the receiver, which is the first.
        let bytes = concat(&[
            &closed_tag_block(b"c:100,s:r1"),
            &closed_tag_block(b"s:relay"),
        ]);

        let run = TagBlocks::parse(&bytes).unwrap();

        assert_eq!(run.source(), Some(b"relay".as_slice()));
        assert_eq!(run.unix_time(), Some(100));
        // The receiver that heard the message is read from the first.
        assert_eq!(run.first().unwrap().source(), Some(b"r1".as_slice()));
        // The last TAG block alone has no time.
        assert_eq!(run.last().unwrap().unix_time(), None);
    }

    #[test]
    fn source_of_a_run_is_read_from_an_earlier_tag_block_when_the_last_has_none() {
        let bytes = concat(&[&closed_tag_block(b"s:r1"), &closed_tag_block(b"g:1-1-7")]);

        let run = TagBlocks::parse(&bytes).unwrap();

        assert_eq!(run.source(), Some(b"r1".as_slice()));
        assert_eq!(run.last().unwrap().source(), None);
    }

    #[test]
    fn source_and_unix_time_of_a_run_are_none_without_the_field() {
        let bytes = concat(&[&closed_tag_block(b"g:1-2-7"), &closed_tag_block(b"n:4")]);

        let run = TagBlocks::parse(&bytes).unwrap();

        assert_eq!(run.source(), None);
        assert_eq!(run.unix_time(), None);
        assert_eq!(TagBlocks::default().source(), None);
        assert_eq!(TagBlocks::default().unix_time(), None);
    }

    #[test]
    fn an_unreadable_last_c_of_a_run_is_not_replaced_by_an_earlier_one() {
        let bytes = concat(&[&closed_tag_block(b"c:100"), &closed_tag_block(b"c:later")]);

        let run = TagBlocks::parse(&bytes).unwrap();

        assert_eq!(run.unix_time(), None);
    }

    #[test]
    fn each_tag_block_of_a_run_has_its_own_checksum_status() {
        let good = closed_tag_block(b"c:100");
        let bad = closed_tag_block_with_bad_checksum(b"s:r1");
        for (parts, expected) in [
            ([&bad, &good, &bad], [false, true, false]),
            ([&good, &bad, &good], [true, false, true]),
            ([&good, &good, &good], [true, true, true]),
        ] {
            let bytes = concat(&[parts[0], parts[1], parts[2]]);

            let run = TagBlocks::parse(&bytes).unwrap();

            let judged: Vec<bool> = run.iter().map(|t| t.checksum_ok).collect();
            assert_eq!(judged, expected);
            assert_eq!(run.checksums_ok(), expected == [true, true, true]);
        }
    }

    #[test]
    fn checksums_ok_holds_for_an_empty_run() {
        assert!(TagBlocks::default().checksums_ok());
    }
}
