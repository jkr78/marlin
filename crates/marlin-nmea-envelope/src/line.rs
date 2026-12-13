//! The line: a sentence, or a lone TAG block run.

use crate::{RawSentence, TagBlocks};

/// One line of NMEA 0183 4.10 input, in the standard's sense (7.4.3): a
/// sentence with the TAG block run before it, if it has one, or a TAG
/// block run with no sentence after it.
///
/// [`parse_line`](crate::parse_line) and the `next_line` of
/// [`OneShot`](crate::OneShot), [`Streaming`](crate::Streaming) and
/// [`Parser`](crate::Parser) yield lines. [`parse`](crate::parse) and
/// [`next_sentence`](crate::SentenceSource::next_sentence) yield the
/// sentences alone.
///
/// The envelope yields each line as sent and links none of them. A lone
/// TAG block run is not attached to the sentence after it, since a line
/// end between them breaks the link (7.4.3), and the lines that a `g:`
/// field groups are not assembled: a sentence of a group whose `s:` or
/// `c:` was sent on another line of it arrives without them.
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
