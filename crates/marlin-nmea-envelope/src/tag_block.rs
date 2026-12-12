//! The TAG block of a parsed sentence.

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
        let digits = self.field(b"c")?;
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

    /// The value of the last field with this code. Its callers read codes
    /// that expect one value, for which IEC 61162-450 (edition 1.1,
    /// 7.2.3.1) rules that the last value is the one to use.
    fn field(&self, code: &[u8]) -> Option<&'a [u8]> {
        self.fields()
            .filter_map(|(found, value)| (found == code).then_some(value))
            .last()
    }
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
}
