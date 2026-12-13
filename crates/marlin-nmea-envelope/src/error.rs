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

    /// The talker ID was shorter than the two bytes the NMEA 0183 standard
    /// requires.
    ///
    /// Proprietary sentences starting with `$P` are a single exception to the
    /// two-byte-talker rule and are recognized by the parser; other short
    /// prefixes produce this error.
    #[error("talker ID is shorter than 2 bytes")]
    TalkerTooShort,

    /// A TAG block prefix (`\...*hh\`) was detected but could not be parsed.
    ///
    /// Reasons include an unterminated opening backslash, a missing `*`
    /// separator inside the TAG block, or invalid hex digits in the TAG
    /// block's own checksum.
    ///
    /// In `Streaming` mode it is also yielded for a TAG block that a CR,
    /// LF, `$` or `!` interrupts before its closing backslash, and for one
    /// that closes with something other than a sentence, a line end or
    /// another TAG block after it. A stream that starts inside a TAG block
    /// yields it for the closing backslash, and again for each further TAG
    /// block before the sentence.
    ///
    /// `OneShot` and `parse` yield it for a TAG block that the frame ends
    /// inside, and for one followed by something other than a sentence or
    /// another TAG block. A frame of well-formed TAG blocks and nothing
    /// else is valid: `OneShot::next_sentence` yields `None` for it, and
    /// `OneShot::next_line` and `parse_line` yield the TAG blocks.
    ///
    /// `TagBlocks::parse` returns it for bytes that are not a TAG block
    /// run: a malformed TAG block, or anything else among the TAG blocks.
    ///
    /// Note: a TAG block checksum *mismatch* does **not**
    /// produce this error — the sentence checksum is authoritative, and the
    /// TAG block content is preserved even if its own checksum is wrong.
    /// Only a structurally malformed TAG block surfaces here.
    #[error("TAG block prefix is malformed")]
    MalformedTagBlock,

    /// In `Streaming` mode: the internal buffer reached its configured
    /// maximum size without producing a complete sentence.
    ///
    /// The parser discards the oldest buffered bytes to make room and
    /// continues. Callers may treat this as a data-quality signal from the
    /// upstream feed.
    #[error("streaming buffer overflowed its configured maximum size")]
    BufferOverflow,
}
