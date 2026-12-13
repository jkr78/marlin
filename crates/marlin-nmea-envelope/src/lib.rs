//! # marlin-nmea-envelope
//!
//! Sans-I/O NMEA 0183 envelope parser.
//!
//! This crate handles the transport-independent framing of NMEA 0183
//! sentences: locating sentence boundaries, verifying the XOR checksum,
//! splitting fields, and recognizing optional NMEA 4.10 TAG blocks. It
//! performs **no I/O** — bytes are pushed in by the caller via
//! [`SentenceSource::feed`], and parsed [`RawSentence`] values are pulled
//! out via [`SentenceSource::next_sentence`].
//!
//! Higher-level crates (`marlin-nmea-0183`, `marlin-ais`) build typed
//! decoders on top of this envelope.
//!
//! # Modes
//!
//! Two sentence sources ship with this crate, both satisfying the same
//! [`SentenceSource`] trait:
//!
//! - [`OneShot`] — takes one frame at a time: the bytes fed before a
//!   pull, which hold one sentence. The pull answers for the frame, with
//!   the sentence, an error, or `None` when the frame holds no sentence
//!   and no fault, and releases it. Designed for transports that provide
//!   the framing themselves, such as single-sentence UDP datagrams, where
//!   terminators are frequently absent.
//!
//! - [`Streaming`] — maintains an internal buffer, scans for sentence
//!   boundaries, and yields sentences as they complete. Designed for
//!   byte-stream transports (TCP, serial).
//!
//! Both share one nom-based parser core. They differ in how they find
//! where a sentence ends (the end of the frame, or a scan that stops at
//! the reserved bytes) and in what they do with junk and with input that
//! holds no sentence.
//!
//! # Examples
//!
//! **One-shot, one sentence per frame — no terminator required:**
//!
//! ```
//! use marlin_nmea_envelope::{OneShot, SentenceSource};
//!
//! // `$GPGGA,123519*77` — checksum 0x77 is XOR of the bytes between `$` and `*`.
//! let mut parser = OneShot::new();
//! parser.feed(b"$GPGGA,123519*77");
//!
//! let sentence = parser.next_sentence().unwrap().unwrap();
//! assert_eq!(sentence.talker, Some(*b"GP"));
//! assert_eq!(sentence.sentence_type, "GGA");
//! assert!(sentence.checksum_ok);
//! ```
//!
//! **Streaming / TCP-style — multiple sentences per feed, terminators
//! consumed:**
//!
//! ```
//! use marlin_nmea_envelope::{Streaming, SentenceSource};
//!
//! let mut parser = Streaming::new();
//! parser.feed(b"$GPGGA,123519*77\r\n$GPGGA,123519*77\r\n");
//!
//! // Can only hold one borrowed sentence at a time — that's the GAT's
//! // contract. Inspect each, then loop for the next.
//! assert_eq!(parser.next_sentence().unwrap().unwrap().sentence_type, "GGA");
//! assert_eq!(parser.next_sentence().unwrap().unwrap().sentence_type, "GGA");
//! assert!(parser.next_sentence().is_none());
//! ```
//!
//! # Choosing the source mode at runtime
//!
//! The [`SentenceSource`] trait uses a GAT for zero-copy borrows (see the
//! trait's documentation) and therefore is not object-safe. Callers who
//! need to choose the source mode at runtime (e.g. from a config file)
//! use the [`Parser`] enum. It is itself a [`SentenceSource`], so the
//! typed parsers in `marlin-nmea-0183` and `marlin-ais` wrap it the same
//! way they wrap [`OneShot`] or [`Streaming`]:
//!
//! ```
//! use marlin_nmea_envelope::Parser;
//!
//! // Mode chosen at runtime (e.g. from config).
//! let use_streaming = true;
//! let mut parser = if use_streaming {
//!     Parser::streaming()
//! } else {
//!     Parser::one_shot()
//! };
//!
//! parser.feed(b"$GPGGA,123519*77\r\n");
//! let sentence = parser.next_sentence().unwrap().unwrap();
//! assert_eq!(sentence.sentence_type, "GGA");
//! ```
//!
//! # Feature flags
//!
//! - `tracing` *(off by default)* — emits `tracing` events for discarded
//!   garbage, skipped TAG blocks, cleared bytes, buffer overflows, and
//!   TAG block checksum mismatches. Add a subscriber in the host
//!   application to see them.
//!
//! # Architectural commitments
//!
//! - Sans-I/O: no sockets, no runtime, no file handles.
//! - One parser core shared by both modes.
//! - `complete` nom parsers only — no `Err::Incomplete` propagation.
//! - Zero-copy borrows: a [`RawSentence`] borrows its bytes from the
//!   parser's internal buffer, or from the slice given to [`parse`]. The
//!   list of its fields is a `Vec`, allocated for each sentence that has
//!   fields.
//! - TAG block checksum mismatches are advisory, not fatal (ADR-0006).

#![no_std]

extern crate alloc;

mod error;
mod one_shot;
mod parser;
mod sentence;
mod source;
mod streaming;
mod tag_block;

#[cfg(test)]
pub(crate) mod testing;

pub use error::EnvelopeError;
pub use one_shot::OneShot;
pub use sentence::RawSentence;
pub use source::SentenceSource;
pub use streaming::{Streaming, DEFAULT_MAX_BUFFER_SIZE};
pub use tag_block::{OwnedTagBlock, TagBlock, TagGroup};

/// Parse a single complete NMEA 0183 sentence from a byte slice.
///
/// This is a lightweight alternative to [`OneShot`] when the caller has
/// a pre-framed byte slice in hand (e.g. one UDP datagram, or a slice
/// extracted from a log file). It accepts:
///
/// - Optional TAG block prefix (`\...*hh\`). Of several TAG blocks before
///   the sentence, the sentence is returned with the last.
/// - Either `$` or `!` as the sentence start.
/// - An optional trailing terminator (`\r\n`, `\n`, or `\r`).
///
/// The returned [`RawSentence`] borrows directly from `bytes` — no
/// copy, no parser state. This is useful for typed decoders in higher
/// crates that have already obtained bytes via their own means and
/// just want the envelope's framing guarantees.
///
/// # Errors
///
/// Any envelope-level failure — missing start delimiter, missing `*`,
/// bad hex digits, checksum mismatch, malformed TAG block — surfaces
/// as [`EnvelopeError`]. Input with no sentence in it, blank or holding
/// only well-formed TAG blocks, is
/// [`EnvelopeError::MissingStartDelimiter`]; it is the one input
/// [`OneShot`] answers differently, with `None`.
pub fn parse(bytes: &[u8]) -> Result<RawSentence<'_>, EnvelopeError> {
    let stripped = parser::strip_terminator(bytes);
    parser::parse_sentence(stripped)
}

/// A [`SentenceSource`] whose source mode is chosen at runtime.
///
/// Use this when the source mode is a configuration choice — "if each
/// datagram is one sentence, use one-shot; else use streaming" — and the
/// caller does not want generics in their signatures. `Parser`
/// implements [`SentenceSource`] itself, so anything generic over a
/// source, including the typed parsers in `marlin-nmea-0183` and
/// `marlin-ais`, accepts it in place of [`OneShot`] or [`Streaming`].
/// This is the only place a mode enum exists in the workspace: the
/// typed layers wrap this one rather than mirroring it.
///
/// Dispatch is a match (static, inlined); there is no heap allocation
/// and no vtable lookup.
///
/// # Example
///
/// ```
/// use marlin_nmea_envelope::Parser;
///
/// let mut parser = Parser::streaming();
/// parser.feed(b"$GPGGA,123519*77\r\n");
/// let sentence = parser.next_sentence().unwrap().unwrap();
/// assert_eq!(sentence.sentence_type, "GGA");
/// ```
#[derive(Debug)]
pub enum Parser {
    /// Single-sentence parser. See [`OneShot`].
    OneShot(OneShot),
    /// Buffered stream parser. See [`Streaming`].
    Streaming(Streaming),
}

impl Parser {
    /// Construct a [`Parser::OneShot`] with default initial capacity.
    #[must_use]
    pub fn one_shot() -> Self {
        Self::OneShot(OneShot::new())
    }

    /// Construct a [`Parser::OneShot`] with a caller-specified initial
    /// buffer capacity. See [`OneShot::with_capacity`].
    #[must_use]
    pub fn one_shot_with_capacity(cap: usize) -> Self {
        Self::OneShot(OneShot::with_capacity(cap))
    }

    /// Construct a [`Parser::Streaming`] with the default maximum buffer
    /// size ([`DEFAULT_MAX_BUFFER_SIZE`]).
    #[must_use]
    pub fn streaming() -> Self {
        Self::Streaming(Streaming::new())
    }

    /// Construct a [`Parser::Streaming`] with a caller-specified maximum
    /// buffer size. See [`Streaming::with_capacity`].
    #[must_use]
    pub fn streaming_with_capacity(max_size: usize) -> Self {
        Self::Streaming(Streaming::with_capacity(max_size))
    }

    /// Push raw bytes into the active source. See
    /// [`SentenceSource::feed`] for the per-mode semantics.
    pub fn feed(&mut self, bytes: &[u8]) {
        match self {
            Self::OneShot(p) => p.feed(bytes),
            Self::Streaming(p) => p.feed(bytes),
        }
    }

    /// Pull the next complete sentence out of the active source. See
    /// [`SentenceSource::next_sentence`] for the per-mode semantics.
    pub fn next_sentence(&mut self) -> Option<Result<RawSentence<'_>, EnvelopeError>> {
        match self {
            Self::OneShot(p) => p.next_sentence(),
            Self::Streaming(p) => p.next_sentence(),
        }
    }
}

impl From<OneShot> for Parser {
    fn from(source: OneShot) -> Self {
        Self::OneShot(source)
    }
}

impl From<Streaming> for Parser {
    fn from(source: Streaming) -> Self {
        Self::Streaming(source)
    }
}

impl SentenceSource for Parser {
    type Item<'a>
        = RawSentence<'a>
    where
        Self: 'a;

    fn feed(&mut self, bytes: &[u8]) {
        Parser::feed(self, bytes);
    }

    fn next_sentence(&mut self) -> Option<Result<RawSentence<'_>, EnvelopeError>> {
        Parser::next_sentence(self)
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod parser_enum_tests {
    use super::{OneShot, Parser, SentenceSource, Streaming};
    use crate::testing::build_sentence;

    #[test]
    fn parser_enum_one_shot_constructs_and_parses() {
        let bytes = build_sentence(b"GPGGA,1,2,3");
        let mut parser = Parser::one_shot();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
    }

    #[test]
    fn parser_enum_streaming_constructs_and_parses_multiple() {
        let s1 = build_sentence(b"GPGGA,a");
        let s2 = build_sentence(b"INHDT,b,T");
        let mut combined = s1.clone();
        combined.extend_from_slice(&s2);

        let mut parser = Parser::streaming();
        parser.feed(&combined);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "HDT"
        );
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn parser_enum_streaming_with_capacity_honors_max_size() {
        let mut parser = Parser::streaming_with_capacity(64);
        parser.feed(&[b'?'; 200]);
        match parser.next_sentence().unwrap() {
            Err(crate::EnvelopeError::BufferOverflow) => {}
            other => panic!("expected BufferOverflow, got {other:?}"),
        }
    }

    #[test]
    fn parser_enum_same_call_shape_for_both_modes() {
        // The same caller code drives both modes through the enum with no
        // branching at the call site — this is the whole point of the
        // runtime-dispatch wrapper.
        fn drive(parser: &mut Parser, bytes: &[u8]) -> Option<&'static str> {
            parser.feed(bytes);
            parser
                .next_sentence()
                .and_then(Result::ok)
                .map(|s| match s.sentence_type {
                    "GGA" => "gga",
                    "HDT" => "hdt",
                    _ => "other",
                })
        }

        let bytes = build_sentence(b"GPGGA,1");
        assert_eq!(drive(&mut Parser::one_shot(), &bytes), Some("gga"));
        assert_eq!(drive(&mut Parser::streaming(), &bytes), Some("gga"));
    }

    #[test]
    fn parser_enum_one_shot_with_capacity_parses() {
        let bytes = build_sentence(b"GPGGA,1");
        let mut parser = Parser::one_shot_with_capacity(8);
        parser.feed(&bytes);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
    }

    #[test]
    fn parser_enum_from_concrete_sources() {
        assert!(matches!(Parser::from(OneShot::new()), Parser::OneShot(_)));
        assert!(matches!(
            Parser::from(Streaming::with_capacity(16)),
            Parser::Streaming(_)
        ));
    }

    #[test]
    fn parser_enum_is_a_sentence_source() {
        // Generic code over `SentenceSource` accepts the enum, so the
        // typed parsers in the higher crates can wrap it.
        fn yields_one<P: SentenceSource>(source: &mut P, bytes: &[u8]) -> bool {
            source.feed(bytes);
            source.next_sentence().is_some_and(|r| r.is_ok())
        }

        let bytes = build_sentence(b"GPGGA,1");
        assert!(yields_one(&mut Parser::one_shot(), &bytes));
        assert!(yields_one(&mut Parser::streaming(), &bytes));
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod parse_tests {
    use super::{parse, EnvelopeError};
    use crate::testing::{
        build_sentence, build_with_bad_tag_checksum, build_with_tag, build_with_wrong_checksum,
        closed_tag_block, closed_tag_block_with_bad_checksum, concat, xor_checksum,
        MALFORMED_TAG_BLOCKS,
    };

    #[test]
    fn parse_reads_a_sentence_with_its_tag_block() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1,2,3");
        let sentence = parse(&bytes).unwrap();
        assert_eq!(sentence.sentence_type, "GGA");
        assert_eq!(
            sentence.tag_block.map(|t| t.content),
            Some(b"c:1577836800".as_slice())
        );
    }

    #[test]
    fn parse_reads_a_sentence_after_several_tag_blocks_with_the_last_one() {
        let relayed = build_with_tag(b"s:relay", b"GPGGA,1,2,3");
        let two = concat(&[&closed_tag_block(b"c:1577836800"), &relayed]);
        let three = concat(&[&closed_tag_block(b"g:1-1-7"), &two]);
        for bytes in [two, three] {
            let sentence = parse(&bytes).unwrap();
            assert_eq!(sentence.sentence_type, "GGA");
            assert_eq!(
                sentence.tag_block.map(|t| t.content),
                Some(b"s:relay".as_slice())
            );
        }
    }

    #[test]
    fn parse_reports_the_checksum_of_the_last_of_several_tag_blocks() {
        let first_mismatches = concat(&[
            &closed_tag_block_with_bad_checksum(b"c:1577836800"),
            &build_with_tag(b"s:relay", b"GPGGA,1,2,3"),
        ]);
        let last_mismatches = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_bad_tag_checksum(b"s:relay", b"GPGGA,1,2,3"),
        ]);
        for (bytes, checksum_ok) in [(first_mismatches, true), (last_mismatches, false)] {
            let tag_block = parse(&bytes).unwrap().tag_block.unwrap();
            assert_eq!(tag_block.content, b"s:relay");
            assert_eq!(tag_block.checksum_ok, checksum_ok);
        }
    }

    #[test]
    fn parse_reports_a_malformed_tag_block_among_several() {
        let relayed = build_with_tag(b"s:relay", b"GPGGA,1,2,3");
        let sentence = build_sentence(b"GPGGA,1,2,3");
        for malformed in MALFORMED_TAG_BLOCKS {
            // Before a well-formed TAG block, and after one.
            let first = concat(&[malformed, &relayed]);
            let last = concat(&[&closed_tag_block(b"c:1577836800"), malformed, &sentence]);
            for bytes in [first, last] {
                assert_eq!(parse(&bytes).unwrap_err(), EnvelopeError::MalformedTagBlock);
            }
        }
    }

    #[test]
    fn parse_gives_a_faulty_sentence_after_several_tag_blocks_its_own_error() {
        let tag_blocks = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &closed_tag_block(b"s:relay"),
        ]);
        let good = build_sentence(b"GPGGA,1,2,3");

        let wrong_checksum = concat(&[&tag_blocks, &build_with_wrong_checksum(b"GPGGA,1,2,3")]);
        assert!(matches!(
            parse(&wrong_checksum).unwrap_err(),
            EnvelopeError::ChecksumMismatch { .. }
        ));
        let cut_before_the_star = concat(&[&tag_blocks, b"$GPGGA,1,2"]);
        assert_eq!(
            parse(&cut_before_the_star).unwrap_err(),
            EnvelopeError::MissingChecksumDelimiter
        );
        let one_digit_short = concat(&[&tag_blocks, &good[..good.len() - 1]]);
        assert_eq!(
            parse(&one_digit_short).unwrap_err(),
            EnvelopeError::InvalidChecksumDigits
        );
    }

    #[test]
    fn parse_reports_junk_after_tag_blocks_as_malformed_tag_block() {
        let one = closed_tag_block(b"c:1577836800");
        let two = concat(&[&one, &closed_tag_block(b"s:relay")]);
        for tag_blocks in [one, two] {
            let bytes = concat(&[&tag_blocks, b"junk"]);
            assert_eq!(parse(&bytes).unwrap_err(), EnvelopeError::MalformedTagBlock);
        }
    }

    #[test]
    fn parse_finds_no_sentence_in_tag_blocks_alone() {
        // TAG blocks with no sentence after them are valid, and hold no
        // sentence for `parse` to return.
        let one = closed_tag_block(b"c:1577836800");
        let two = concat(&[&closed_tag_block(b"g:1-2-7"), &one]);
        for tag_blocks in [one, two] {
            assert_eq!(
                parse(&tag_blocks).unwrap_err(),
                EnvelopeError::MissingStartDelimiter
            );
        }
    }

    #[test]
    fn parse_finds_no_sentence_in_blank_input() {
        for blank in [b"".as_slice(), b"\r\n", b"\n", b"\r"] {
            assert_eq!(
                parse(blank).unwrap_err(),
                EnvelopeError::MissingStartDelimiter
            );
        }
    }

    #[test]
    fn parse_finds_no_sentence_in_tag_blocks_with_a_terminator() {
        for terminator in [b"\r\n".as_slice(), b"\n", b"\r"] {
            let bytes = concat(&[&closed_tag_block(b"c:1577836800"), terminator]);
            assert_eq!(
                parse(&bytes).unwrap_err(),
                EnvelopeError::MissingStartDelimiter
            );
        }
    }

    #[test]
    fn parse_takes_the_first_star_of_a_tag_block_for_its_checksum() {
        // `c:1*5`, then `*hh` with hh the XOR of `c:1*5`: a TAG block if the
        // last star opened the checksum, malformed since the first one does.
        let two_stars = closed_tag_block(b"c:1*5");
        let bytes = concat(&[&two_stars, &build_sentence(b"GPGGA,1,2,3")]);
        assert_eq!(parse(&bytes).unwrap_err(), EnvelopeError::MalformedTagBlock);
    }

    #[test]
    fn parse_reads_a_tag_block_with_no_content() {
        let bytes = concat(&[&closed_tag_block(b""), &build_sentence(b"GPGGA,1,2,3")]);
        let tag_block = parse(&bytes).unwrap().tag_block.unwrap();
        assert_eq!(tag_block.content, b"");
        assert!(tag_block.checksum_ok);
    }

    #[test]
    fn parse_names_the_declared_and_the_computed_checksum_in_a_mismatch() {
        // The sentence declares 0x00; the XOR of its body is not zero.
        let computed = xor_checksum(b"GPGGA,1");
        assert_ne!(computed, 0x00);
        assert_eq!(
            parse(b"$GPGGA,1*00").unwrap_err(),
            EnvelopeError::ChecksumMismatch {
                expected: 0x00,
                found: computed,
            }
        );
    }
}
