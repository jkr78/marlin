//! The checksum policy of a source.

/// What a source demands of a sentence's checksum before it yields the
/// sentence (ADR-0023).
///
/// A source has the policy it was built with, set by
/// [`OneShot::with_checksum_policy`],
/// [`Streaming::with_checksum_policy`] or
/// [`Parser::with_checksum_policy`]. [`parse`] and [`parse_line`] take
/// no policy and require the checksum.
///
/// Under either value a checksum that is there must match, and a `*`
/// must be followed by two hex digits: a sentence that fails the first
/// is
/// [`EnvelopeError::ChecksumMismatch`](crate::EnvelopeError::ChecksumMismatch),
/// and one that fails the second is
/// [`EnvelopeError::InvalidChecksumDigits`](crate::EnvelopeError::InvalidChecksumDigits).
/// No value of the checksum stands for "not computed": `*00` must match
/// as any other does.
///
/// The policy is about the checksum of the sentence alone. The checksum
/// of a TAG block rejects nothing under either value (ADR-0006).
///
/// # Example
///
/// ```
/// use marlin_nmea_envelope::{ChecksumPolicy, EnvelopeError, OneShot};
///
/// let mut parser = OneShot::new().with_checksum_policy(ChecksumPolicy::Optional);
///
/// // No checksum: yielded, and marked.
/// parser.feed(b"$GPGGA,123519");
/// assert!(!parser.next_sentence().unwrap().unwrap().checksum_ok);
///
/// // A checksum that does not match is an error all the same.
/// parser.feed(b"$GPGGA,123519*00");
/// assert!(matches!(
///     parser.next_sentence(),
///     Some(Err(EnvelopeError::ChecksumMismatch { .. }))
/// ));
/// ```
///
/// [`OneShot::with_checksum_policy`]: crate::OneShot::with_checksum_policy
/// [`Streaming::with_checksum_policy`]: crate::Streaming::with_checksum_policy
/// [`Parser::with_checksum_policy`]: crate::Parser::with_checksum_policy
/// [`parse`]: crate::parse
/// [`parse_line`]: crate::parse_line
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ChecksumPolicy {
    /// The sentence must have a checksum. A sentence with none is
    /// [`EnvelopeError::MissingChecksumDelimiter`](crate::EnvelopeError::MissingChecksumDelimiter).
    /// The default.
    #[default]
    Required,

    /// The sentence may have no checksum, as some devices send it. It is
    /// then yielded with [`RawSentence::checksum_ok`] `false`.
    ///
    /// A sentence with no checksum has no `*` to end it, so it ends at a
    /// line end:
    ///
    /// - in [`OneShot`], at the first CR or LF of the frame, or at the
    ///   end of the frame. What stands after that line end is ignored,
    ///   as what stands after a checksum is;
    /// - in [`Streaming`], at a CR or an LF, and it is not yielded until
    ///   one arrives. A `$`, `!` or `\` that arrives first is
    ///   [`EnvelopeError::MissingChecksumDelimiter`](crate::EnvelopeError::MissingChecksumDelimiter),
    ///   as it is under [`Required`](Self::Required): the next sentence
    ///   began before this one ended. So a sentence with no checksum is
    ///   not yielded when the next one follows it with no line end
    ///   between them.
    ///
    /// A sentence that was cut short before its `*` is yielded, by
    /// [`Streaming`] when its line end still arrived and by [`OneShot`]
    /// always: nothing tells it from one that was sent whole.
    ///
    /// [`RawSentence::checksum_ok`]: crate::RawSentence::checksum_ok
    /// [`OneShot`]: crate::OneShot
    /// [`Streaming`]: crate::Streaming
    Optional,
}
