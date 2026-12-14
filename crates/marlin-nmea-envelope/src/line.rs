//! The line: a sentence, or a lone TAG block run.

use crate::{RawSentence, TagBlocks};

/// One line of NMEA 0183 4.10 input, in the standard's sense (7.4.3): a
/// sentence with the TAG block run before it, if it has one, or a TAG
/// block run with no sentence after it.
///
/// [`parse_line`](crate::parse_line) and the `next_line` of
/// [`OneShot`](crate::OneShot), [`Streaming`](crate::Streaming) and
/// [`Parser`](crate::Parser) yield lines, and generic code pulls them
/// through [`LineSource`](crate::LineSource). [`parse`](crate::parse) and
/// [`next_sentence`](crate::SentenceSource::next_sentence) yield the
/// sentences alone.
///
/// A source yields each line as sent and links none of them. A lone
/// TAG block run is not attached to the sentence after it, since a line
/// end between them breaks the link (7.4.3), and the lines that a `g:`
/// field groups are not assembled: a sentence of a TAG block group whose
/// `s:` or `c:` was sent on another line of it arrives without them. A
/// [`TagBlockGroupAssembler`](crate::TagBlockGroupAssembler) assembles
/// the groups from the lines a caller feeds it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Line<'a> {
    /// A sentence. The TAG block run that stood directly before it is
    /// its [`tag_blocks`](RawSentence::tag_blocks).
    Sentence(RawSentence<'a>),

    /// A lone TAG block run: one or more TAG blocks with no sentence
    /// after them. Never empty.
    TagBlocks(TagBlocks<'a>),
}

impl<'a> Line<'a> {
    /// The TAG block run of the line: the run that stood before the
    /// sentence, which is empty when it had none, or the lone run.
    #[must_use]
    pub fn tag_blocks(&self) -> TagBlocks<'a> {
        match self {
            Self::Sentence(sentence) => sentence.tag_blocks,
            Self::TagBlocks(run) => *run,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use crate::{
        parse_line,
        testing::{build_sentence, build_with_tag, closed_tag_block},
    };

    #[test]
    fn a_line_gives_its_tag_block_run_whichever_kind_it_is() {
        let tagged = build_with_tag(b"s:r1", b"GPGGA,1");
        let untagged = build_sentence(b"GPGGA,1");
        let lone = closed_tag_block(b"c:1577836800");

        let of_tagged = parse_line(&tagged).unwrap().tag_blocks();
        let of_untagged = parse_line(&untagged).unwrap().tag_blocks();
        let of_lone = parse_line(&lone).unwrap().tag_blocks();

        assert_eq!(of_tagged.source(), Some(b"r1".as_slice()));
        assert!(of_untagged.is_empty());
        assert_eq!(of_lone.as_bytes(), lone);
    }
}
