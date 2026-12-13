//! The TAG block of a parsed sentence.

use alloc::vec::Vec;

/// The sentence group of a TAG block, from its `g:` field: this
/// sentence is `part` of `total`, in the group `id`.
///
/// A sender gives the sentences of one multi-sentence message the same
/// `id`, so two stations that reuse an AIVDM sequential id can still be
/// told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct TagGroup {
    /// The 1-based position of the sentence in the group.
    pub part: u32,
    /// The number of sentences in the group.
    pub total: u32,
    /// The identifier the sender gave the group.
    pub id: u32,
}

/// The NMEA 4.10 TAG block that preceded a sentence, borrowed from the
/// same buffer as the [`RawSentence`](crate::RawSentence) that carries it.
///
/// A parser is the usual source of one; [`TagBlock::new`] builds one from
/// its parts.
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
    /// When several TAG blocks precede a sentence, the others are not
    /// judged.
    pub checksum_ok: bool,
}

impl<'a> TagBlock<'a> {
    /// A TAG block with this content, and whether its checksum matched.
    /// The checksum that was sent is not kept, so `checksum_ok` is taken
    /// as given and not compared with `content`.
    #[must_use]
    pub fn new(content: &'a [u8], checksum_ok: bool) -> Self {
        Self {
            content,
            checksum_ok,
        }
    }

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
        parse_u64(self.field(b"c")?)
    }

    /// The sentence group, from the last `g:` field, written
    /// `part-total-id`. Empty parts are dropped, so `1-2--001` reads as
    /// 1, 2, 1. `None` if the TAG block has no `g:` field, or if the last
    /// one is not exactly three numbers of ASCII digits that fit a `u32`.
    #[must_use]
    pub fn group(&self) -> Option<TagGroup> {
        let mut numbers = self
            .field(b"g")?
            .split(|&b| b == b'-')
            .filter(|part| !part.is_empty())
            .map(parse_u32);
        let part = numbers.next()??;
        let total = numbers.next()??;
        let id = numbers.next()??;
        if numbers.next().is_some() {
            return None;
        }
        Some(TagGroup { part, total, id })
    }

    /// The line count, the value of the last `n:` field. `None` if the
    /// TAG block has none, or if it is not one or more ASCII digits that
    /// fit a `u64`.
    #[must_use]
    pub fn line_count(&self) -> Option<u64> {
        parse_u64(self.field(b"n")?)
    }

    /// The relative time, the value of the last `r:` field. `None` if the
    /// TAG block has none, or if it is not one or more ASCII digits that
    /// fit a `u64`.
    #[must_use]
    pub fn relative_time(&self) -> Option<u64> {
        parse_u64(self.field(b"r")?)
    }

    /// The destination identification, the value of the last `d:` field
    /// as sent.
    #[must_use]
    pub fn destination(&self) -> Option<&'a [u8]> {
        self.field(b"d")
    }

    /// The text string, the value of the last `t:` field as sent.
    #[must_use]
    pub fn text(&self) -> Option<&'a [u8]> {
        self.field(b"t")
    }

    /// A copy that does not borrow the buffer the sentence came from.
    #[must_use]
    pub fn to_owned_block(&self) -> OwnedTagBlock {
        OwnedTagBlock::from(*self)
    }

    /// The value of the last field with this code. Its callers read codes
    /// that expect one value, for which IEC 61162-450 (edition 1.1,
    /// 7.2.3.1) rules that the last value is the one to use.
    fn field(&self, code: &[u8]) -> Option<&'a [u8]> {
        self.fields()
            .filter_map(|(found, value)| (found == code).then_some(value))
            .last()
    }
}

/// A [`TagBlock`] that owns its bytes, for a value that outlives the
/// buffer the sentence was read from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct OwnedTagBlock {
    /// The bytes of [`TagBlock::content`].
    pub content: Vec<u8>,
    /// The value of [`TagBlock::checksum_ok`].
    pub checksum_ok: bool,
}

impl OwnedTagBlock {
    /// The borrowed view of the same TAG block.
    #[must_use]
    pub fn as_tag_block(&self) -> TagBlock<'_> {
        TagBlock::new(&self.content, self.checksum_ok)
    }
}

impl From<TagBlock<'_>> for OwnedTagBlock {
    fn from(block: TagBlock<'_>) -> Self {
        Self {
            content: block.content.to_vec(),
            checksum_ok: block.checksum_ok,
        }
    }
}

fn parse_u64(digits: &[u8]) -> Option<u64> {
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

fn parse_u32(digits: &[u8]) -> Option<u32> {
    u32::try_from(parse_u64(digits)?).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use alloc::vec::Vec;

    use super::TagBlock;
    use crate::{
        parse,
        testing::{build_with_bad_tag_checksum, build_with_tag},
    };

    #[test]
    fn new_builds_what_the_parser_returns_for_either_checksum_result() {
        let matched = build_with_tag(b"c:1577836800", b"GPGGA,1");
        let mismatched = build_with_bad_tag_checksum(b"c:1577836800", b"GPGGA,1");

        assert_eq!(
            Some(TagBlock::new(b"c:1577836800", true)),
            parse(&matched).unwrap().tag_block
        );
        assert_eq!(
            Some(TagBlock::new(b"c:1577836800", false)),
            parse(&mismatched).unwrap().tag_block
        );
    }

    #[test]
    fn tag_block_with_a_matching_checksum_reports_it_ok() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

        assert_eq!(tag_block.content, b"c:1577836800");
        assert!(tag_block.checksum_ok);
    }

    #[test]
    fn tag_block_with_a_mismatched_checksum_is_kept_and_reports_it() {
        let bytes = build_with_bad_tag_checksum(b"c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

        assert_eq!(tag_block.content, b"c:1577836800");
        assert!(!tag_block.checksum_ok);
    }

    #[test]
    fn source_reads_the_s_field_among_others() {
        let bytes = build_with_tag(b"g:1-2-73874,s:r003669959,c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

        assert_eq!(tag_block.source(), Some(b"r003669959".as_slice()));
    }

    #[test]
    fn source_is_none_without_an_s_field() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

        assert_eq!(tag_block.source(), None);
    }

    #[test]
    fn source_is_empty_when_the_s_field_has_no_value() {
        let bytes = build_with_tag(b"s:,c:1577836800", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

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

            let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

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

            let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

            assert_eq!(tag_block.unix_time(), None, "content {content:?}");
        }
    }

    #[test]
    fn fields_yields_each_code_and_value_in_order() {
        let bytes = build_with_tag(b"s:r1,nocolon,t:a:b,,c:5,x:", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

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

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

        assert_eq!(tag_block.source(), Some(b"second".as_slice()));
        assert_eq!(tag_block.unix_time(), Some(2));
    }

    #[test]
    fn an_unreadable_last_c_field_is_not_replaced_by_an_earlier_one() {
        let bytes = build_with_tag(b"c:1577836800,c:later", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();

        assert_eq!(tag_block.unix_time(), None);
    }

    #[test]
    fn group_reads_part_total_and_id() {
        let block = TagBlock::new(b"s:r1,g:1-2-73874", true);
        let group = block.group().unwrap();
        assert_eq!((group.part, group.total, group.id), (1, 2, 73874));
    }

    #[test]
    fn group_drops_empty_parts_and_reads_the_last_field() {
        let group = TagBlock::new(b"g:9-9-9,g:1-2--001", true).group().unwrap();
        assert_eq!((group.part, group.total, group.id), (1, 2, 1));
    }

    #[test]
    fn group_needs_exactly_three_numbers() {
        for content in [
            &b"g:1-2"[..],
            b"g:1-2-3-4",
            b"g:",
            b"g:1-x-3",
            b"g:1--2",
            b"g:1-2-+3",
            b"n:1",
        ] {
            assert_eq!(None, TagBlock::new(content, true).group(), "{content:?}");
        }
        assert_eq!(None, TagBlock::new(b"g:1-2-4294967296", true).group());
    }

    #[test]
    fn numbers_are_ascii_digits_only() {
        let block = TagBlock::new(b"n:157036,r:77", true);
        assert_eq!(Some(157_036), block.line_count());
        assert_eq!(Some(77), block.relative_time());
        for content in [
            &b"n:+5"[..],
            b"n: 5",
            b"n:-5",
            b"n:",
            b"n:99999999999999999999",
        ] {
            assert_eq!(
                None,
                TagBlock::new(content, true).line_count(),
                "{content:?}"
            );
        }
    }

    #[test]
    fn destination_and_text_are_the_last_value_as_sent() {
        let block = TagBlock::new(b"d:a,d:dest,t:x:y", true);
        assert_eq!(Some(&b"dest"[..]), block.destination());
        assert_eq!(Some(&b"x:y"[..]), block.text());
        assert_eq!(None, TagBlock::new(b"s:a", true).text());
    }

    #[test]
    fn owned_block_reads_the_same() {
        let borrowed = TagBlock::new(b"s:a,g:1-2-3", false);
        let owned = borrowed.to_owned_block();
        assert_eq!(borrowed, owned.as_tag_block());
        assert!(!owned.checksum_ok);
    }
}
