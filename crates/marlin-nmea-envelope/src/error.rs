//! Error type for the envelope parser.
//!
//! All parsing failures surface as [`EnvelopeError`]. The enum is
//! `#[non_exhaustive]` so additional variants can be added in future
//! versions without a breaking change; downstream consumers must include a
//! wildcard arm.

/// All errors returned by the envelope parser.
///
/// The parser is panic-free on all input; every malformed byte sequence
/// produces a variant of this enum instead.
///
/// A variant with named fields is `#[non_exhaustive]` too, so that it
/// can gain a field in a minor version: a pattern on one ends in `..`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EnvelopeError {
    /// A sentence did not begin with `$` or `!`.
    ///
    /// `OneShot` and `parse` yield it for a frame that does not open with
    /// `$`, `!` or a TAG block, junk before a whole sentence included.
    /// `parse` also returns it for input with no sentence in it: blank,
    /// or holding only well-formed TAG blocks. `parse_line` returns it
    /// for blank input. `Streaming` never yields it: bytes before a start
    /// byte are skipped without an error.
    #[error("sentence did not begin with '$' or '!'")]
    MissingStartDelimiter,

    /// No `*` was found before the end of the sentence body.
    ///
    /// The `*` introduces the two-digit hex checksum. Without it the
    /// sentence cannot be validated.
    ///
    /// In `Streaming` mode the sentence body ends at a CR, LF, `$`, `!` or
    /// `\`; this variant means one of them arrived before the `*`, as
    /// after a truncated sentence. `OneShot` and `parse` yield it for a
    /// frame that ends before the `*`.
    ///
    /// A source whose checksum policy is
    /// [`ChecksumPolicy::Optional`](crate::ChecksumPolicy::Optional)
    /// yields a sentence with no `*` as a sentence, and gives this
    /// variant in the one case that value's doc names.
    #[error("sentence is missing the '*' checksum delimiter")]
    MissingChecksumDelimiter,

    /// The two characters following `*` were not valid hexadecimal digits.
    ///
    /// Hex digits are case-insensitive (both `*5A` and `*5a` are accepted);
    /// only non-hex bytes trigger this variant. In `Streaming` mode that
    /// includes a CR, LF, `$`, `!` or `\` in a digit's place. `OneShot`
    /// and `parse` also yield it for a frame that ends before the second
    /// digit.
    #[error("checksum digits after '*' are not valid hexadecimal")]
    InvalidChecksumDigits,

    /// The computed XOR checksum did not match the one declared in the
    /// sentence.
    ///
    /// The sentence is otherwise structurally well-formed. `expected` is the
    /// checksum declared after `*` in the sentence; `found` is the checksum
    /// computed from the body by XOR.
    #[error("checksum mismatch: expected {expected:#04x}, computed {found:#04x}")]
    #[non_exhaustive]
    ChecksumMismatch {
        /// The checksum declared by the sentence (hex digits after `*`).
        expected: u8,
        /// The checksum computed by `XOR`-ing the body bytes.
        found: u8,
    },

    /// The sentence type (the address after the talker, or the whole
    /// address of a proprietary sentence) contained bytes that are not
    /// valid UTF-8.
    ///
    /// Real NMEA sentence types are always ASCII, so this effectively means
    /// the input is corrupt.
    #[error("sentence type contains invalid UTF-8")]
    InvalidUtf8InSentenceType,

    /// The talker was shorter than the two bytes the NMEA 0183 standard
    /// requires.
    ///
    /// Proprietary sentences starting with `$P` are a single exception to the
    /// two-byte-talker rule and are recognized by the parser; other short
    /// prefixes produce this error.
    #[error("talker is shorter than 2 bytes")]
    TalkerTooShort,

    /// A TAG block (`\...*hh\`) is malformed or unclosed, or something
    /// other than a sentence, a line end or another TAG block follows it.
    ///
    /// A malformed TAG block is closed but has no `*` separator, or what
    /// follows its first `*` is not two hex digits.
    ///
    /// In `Streaming` mode a TAG block is unclosed when a CR, LF, `$` or
    /// `!` comes before its closing backslash. A stream that starts
    /// inside a TAG block yields the error for the closing backslash.
    ///
    /// In `OneShot` and `parse` a TAG block is unclosed when the frame
    /// ends inside it, and a line end after a TAG block is junk unless it
    /// ends the frame. A frame of well-formed TAG blocks and nothing
    /// else is valid: `OneShot::next_sentence` yields `None` for it, and
    /// `OneShot::next_line` and `parse_line` yield the TAG blocks.
    ///
    /// `TagBlocks::parse` returns it for bytes that are not a TAG block
    /// run: a malformed TAG block, or anything else among the TAG blocks.
    ///
    /// Note: a TAG block checksum *mismatch* does **not**
    /// produce this error — the sentence checksum is authoritative, and the
    /// TAG block content is preserved even if its own checksum is wrong.
    #[error("TAG block is malformed, unclosed, or has junk next to it")]
    MalformedTagBlock,

    /// In `Streaming` mode: a line ran past the maximum line length. A
    /// sentence or a TAG block run that has not ended within that many
    /// bytes yields this error once, and the source scans on.
    ///
    /// [`Streaming`](crate::Streaming#maximum-line-length) says how a
    /// line is measured and where scanning resumes. `OneShot` and `parse`
    /// never yield it: a frame is as long as the caller makes it.
    #[error("line ran past the maximum line length of {max_line_len} bytes")]
    #[non_exhaustive]
    LineTooLong {
        /// The maximum,
        /// [`Streaming::max_line_len`](crate::Streaming::max_line_len).
        max_line_len: usize,
    },
}

/// The errors of a TAG block group: what reading a `g:` field and
/// feeding a line to a
/// [`TagBlockGroupAssembler`](crate::TagBlockGroupAssembler) can return.
///
/// It is apart from [`EnvelopeError`], which is what parsing a line
/// yields: no parser returns one of these.
///
/// A variant with named fields is `#[non_exhaustive]` too, so that it
/// can gain a field in a minor version: a pattern on one ends in `..`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EnvelopeGroupError {
    /// A `g:` field does not read as `<line>-<total>-<code>`: three
    /// whole numbers joined by hyphens, each of ASCII digits alone and
    /// fitting a `u32`, with the line number from 1 to the total.
    #[error("`g:` field does not read as <line>-<total>-<code>")]
    InvalidGrouping,

    /// A line of a TAG block group is not the one its group expects
    /// next: its line number is not the next one, its total differs
    /// from the group's, or it is not a first line and no group is open
    /// on its group code. A repeated line is one of these. A first line
    /// never is.
    ///
    /// An open group on the group code is discarded, with a record of
    /// its own.
    #[error("line of a TAG block group is out of order")]
    LineOutOfOrder,

    /// The first line of a TAG block group gives a total above the
    /// number of lines the assembler takes in one group. No group is
    /// opened, and one open on its group code stays open.
    #[error("TAG block group of {total} lines is above the limit of {max_lines}")]
    #[non_exhaustive]
    TooManyLines {
        /// The total the line gave.
        total: u32,
        /// The limit,
        /// [`TagBlockGroupAssembler::max_lines`](crate::TagBlockGroupAssembler::max_lines).
        max_lines: u32,
    },
}
