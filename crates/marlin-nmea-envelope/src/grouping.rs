//! The `g:` field of a TAG block: where a line stands in its TAG block
//! group.

use crate::{tag_block::whole_number, EnvelopeGroupError};

/// The value of a `g:` field: the place of a line in its TAG block
/// group, which NMEA 0183 4.10 (7.9.3) writes as
/// `g:<line>-<total>-<code>`.
///
/// [`TagBlock::grouping`](crate::TagBlock::grouping) and
/// [`TagBlocks::grouping`](crate::TagBlocks::grouping) read one. A
/// value they return has `1 <= line <= total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Grouping {
    /// The number of this line within its TAG block group, counted
    /// from 1.
    pub line: u32,

    /// How many lines the TAG block group has.
    pub total: u32,

    /// The group code, which tells the TAG block group from the others
    /// of its sender. It is compared as a number: `05649` and `5649` are one
    /// code. NMEA 0183 4.10 counts it from 1; a sender's 0 is read as
    /// sent.
    pub code: u32,
}

impl Grouping {
    /// Read the value of a `g:` field, what stands after the colon.
    ///
    /// [`EnvelopeGroupError::InvalidGrouping`], which states the rule,
    /// when it does not read.
    pub(crate) fn parse(value: &[u8]) -> Result<Self, EnvelopeGroupError> {
        let mut parts = value.split(|&b| b == b'-');
        let mut number = || {
            let digits = parts.next()?;
            u32::try_from(whole_number(digits)?).ok()
        };
        let (Some(line), Some(total), Some(code)) = (number(), number(), number()) else {
            return Err(EnvelopeGroupError::InvalidGrouping);
        };
        if parts.next().is_some() || line == 0 || line > total {
            return Err(EnvelopeGroupError::InvalidGrouping);
        }
        Ok(Self { line, total, code })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::Grouping;
    use crate::{
        parse,
        testing::{build_with_tag, closed_tag_block, closed_tag_block_with_bad_checksum, concat},
        EnvelopeGroupError, TagBlocks,
    };

    #[test]
    fn grouping_reads_the_line_number_the_total_and_the_group_code() {
        let bytes = build_with_tag(b"g:2-3-73874", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(
            tag_block.grouping(),
            Ok(Some(Grouping {
                line: 2,
                total: 3,
                code: 73874
            }))
        );
    }

    #[test]
    fn grouping_is_read_wherever_g_stands_in_the_tag_block() {
        let bytes = build_with_tag(b"s:APIDSSRC1,g:1-2-7,n:8851", b"GPGGA,1");

        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();

        assert_eq!(
            tag_block.grouping(),
            Ok(Some(Grouping {
                line: 1,
                total: 2,
                code: 7
            }))
        );
    }

    #[test]
    fn group_code_is_read_as_a_number() {
        for (content, expected) in [
            (b"g:1-2-05649".as_slice(), 5649_u32),
            (b"g:1-2-0", 0),
            (b"g:1-2-993623", 993_623),
            (b"g:1-2-4294967295", u32::MAX),
        ] {
            let run = closed_tag_block(content);

            let grouping = TagBlocks::parse(&run).unwrap().grouping().unwrap().unwrap();

            assert_eq!(grouping.code, expected, "content {content:?}");
        }
    }

    #[test]
    fn a_line_number_and_a_total_may_be_zero_padded() {
        let run = closed_tag_block(b"g:01-002-7");

        let grouping = TagBlocks::parse(&run).unwrap().grouping().unwrap().unwrap();

        assert_eq!((grouping.line, grouping.total), (1, 2));
    }

    #[test]
    fn a_single_line_group_reads() {
        let run = closed_tag_block(b"g:1-1-7");

        let grouping = TagBlocks::parse(&run).unwrap().grouping().unwrap().unwrap();

        assert_eq!((grouping.line, grouping.total), (1, 1));
    }

    #[test]
    fn grouping_is_none_without_a_g_field() {
        let tagged = build_with_tag(b"s:r1,c:1577836800", b"GPGGA,1");
        let untagged = TagBlocks::default();

        let tag_block = parse(&tagged).unwrap().tag_blocks.last().unwrap();

        assert_eq!(tag_block.grouping(), Ok(None));
        assert_eq!(parse(&tagged).unwrap().tag_blocks.grouping(), Ok(None));
        assert_eq!(untagged.grouping(), Ok(None));
    }

    #[test]
    fn grouping_is_an_error_when_g_is_not_three_numbers_in_range() {
        for content in [
            b"g:".as_slice(),
            b"g:1",
            b"g:1-2",
            b"g:1-2-",
            b"g:-2-7",
            b"g:1--7",
            b"g:1-2-7-9",
            b"g:1-2-7-",
            b"g:a-2-7",
            b"g:1-2-7x",
            b"g:1-2-7 ",
            b"g:1-2-7:x",
            b"g:1-2- 7",
            b"g:+1-2-7",
            b"g:1.0-2-7",
            b"g:0-2-7",
            b"g:0-0-7",
            b"g:3-2-7",
            b"g:4294967296-4294967296-7",
            b"g:1-4294967296-7",
            b"g:1-2-4294967296",
            b"g:1-2-18446744073709551616",
        ] {
            let run = closed_tag_block(content);

            let tag_blocks = TagBlocks::parse(&run).unwrap();

            assert_eq!(
                tag_blocks.grouping(),
                Err(EnvelopeGroupError::InvalidGrouping),
                "content {content:?}"
            );
            assert_eq!(
                tag_blocks.last().unwrap().grouping(),
                Err(EnvelopeGroupError::InvalidGrouping),
                "content {content:?}"
            );
        }
    }

    #[test]
    fn a_field_whose_code_is_not_exactly_g_is_another_field() {
        // Codes are matched as sent: feeds use `t:` and `T:` for two
        // different fields.
        for content in [
            b"G:1-2-7".as_slice(),
            b"s:r1, g:1-2-7",
            b"g :1-2-7",
            b"g",
            b"gg:1-2-7",
        ] {
            let run = closed_tag_block(content);

            let tag_blocks = TagBlocks::parse(&run).unwrap();

            assert_eq!(tag_blocks.grouping(), Ok(None), "content {content:?}");
            assert_eq!(
                tag_blocks.last().unwrap().grouping(),
                Ok(None),
                "content {content:?}"
            );
        }
    }

    #[test]
    fn the_last_g_of_a_tag_block_is_the_one_read() {
        let run = closed_tag_block(b"g:1-2-7,s:r1,g:2-2-9");

        let tag_blocks = TagBlocks::parse(&run).unwrap();

        let of_the_tag_block = tag_blocks.last().unwrap().grouping().unwrap().unwrap();
        assert_eq!((of_the_tag_block.line, of_the_tag_block.code), (2, 9));
        let of_the_run = tag_blocks.grouping().unwrap().unwrap();
        assert_eq!((of_the_run.line, of_the_run.code), (2, 9));
    }

    #[test]
    fn the_last_g_of_a_run_is_the_one_read() {
        let run = concat(&[
            &closed_tag_block(b"g:1-2-7,s:receiver"),
            &closed_tag_block(b"g:1-4-9,s:relay"),
            &closed_tag_block(b"c:1577836800"),
        ]);

        let tag_blocks = TagBlocks::parse(&run).unwrap();

        assert_eq!(
            tag_blocks.grouping(),
            Ok(Some(Grouping {
                line: 1,
                total: 4,
                code: 9
            }))
        );
        // Each TAG block still reads its own.
        assert_eq!(
            tag_blocks.first().unwrap().grouping(),
            Ok(Some(Grouping {
                line: 1,
                total: 2,
                code: 7
            }))
        );
        assert_eq!(tag_blocks.last().unwrap().grouping(), Ok(None));
    }

    #[test]
    fn an_unreadable_last_g_is_not_replaced_by_an_earlier_one() {
        let in_one_tag_block = closed_tag_block(b"g:1-2-7,g:later");
        let across_a_run = concat(&[&closed_tag_block(b"g:1-2-7"), &closed_tag_block(b"g:2-1-7")]);

        for run in [&in_one_tag_block, &across_a_run] {
            assert_eq!(
                TagBlocks::parse(run).unwrap().grouping(),
                Err(EnvelopeGroupError::InvalidGrouping)
            );
        }
        let tag_block = TagBlocks::parse(&in_one_tag_block).unwrap().last().unwrap();
        assert_eq!(
            tag_block.grouping(),
            Err(EnvelopeGroupError::InvalidGrouping)
        );
    }

    #[test]
    fn an_unreadable_earlier_g_does_not_spoil_the_last_one() {
        let run = concat(&[
            &closed_tag_block(b"g:broken"),
            &closed_tag_block(b"g:2-2-7"),
        ]);

        let grouping = TagBlocks::parse(&run).unwrap().grouping().unwrap().unwrap();

        assert_eq!((grouping.line, grouping.total, grouping.code), (2, 2, 7));
    }

    #[test]
    fn grouping_is_read_from_a_tag_block_whose_checksum_mismatched() {
        let run = closed_tag_block_with_bad_checksum(b"g:1-2-7");

        let tag_blocks = TagBlocks::parse(&run).unwrap();

        assert!(!tag_blocks.checksums_ok());
        let expected = Ok(Some(Grouping {
            line: 1,
            total: 2,
            code: 7,
        }));
        assert_eq!(tag_blocks.grouping(), expected);
        assert_eq!(tag_blocks.last().unwrap().grouping(), expected);
    }
}
