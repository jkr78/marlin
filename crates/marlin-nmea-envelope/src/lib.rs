//! # marlin-nmea-envelope
//!
//! Sans-I/O NMEA 0183 envelope parser.
//!
//! This crate handles the transport-independent framing of NMEA 0183
//! sentences: locating sentence boundaries, verifying the XOR checksum,
//! splitting fields, and recognizing optional NMEA 4.10 TAG blocks. It
//! performs **no I/O** — bytes are pushed into a sentence source by the
//! caller with its `feed`, and parsed [`RawSentence`] values are pulled
//! out with its `next_sentence`.
//!
//! Higher-level crates (`marlin-nmea-0183`, `marlin-ais`) build typed
//! decoders on top of this envelope.
//!
//! # Modes
//!
//! Two sentence sources ship with this crate. Each has `feed` and
//! `next_sentence` as methods of its own, and both satisfy the
//! [`SentenceSource`] trait, which generic code bounds on, and the
//! [`LineSource`] trait, for generic code that pulls lines:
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
//! # Checksum policy
//!
//! A source requires a checksum on every sentence unless it is built
//! with [`ChecksumPolicy::Optional`], for a device that sends none.
//! Such a source yields a sentence that has no checksum, with
//! [`RawSentence::checksum_ok`] `false`; a checksum that is there must
//! match all the same. [`parse`] and [`parse_line`] take no policy and
//! require the checksum.
//!
//! ```
//! use marlin_nmea_envelope::{ChecksumPolicy, Streaming};
//!
//! let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
//! parser.feed(b"$GPGGA,123519\r\n$GPGGA,123519*77\r\n");
//!
//! assert!(!parser.next_sentence().unwrap().unwrap().checksum_ok);
//! assert!(parser.next_sentence().unwrap().unwrap().checksum_ok);
//! ```
//!
//! # TAG blocks and lines
//!
//! A sentence is yielded with its TAG block run, every TAG block that
//! stood directly before it, as [`RawSentence::tag_blocks`]. NMEA 0183
//! 4.10 also allows TAG blocks with no sentence after them. Such a lone
//! TAG block run holds no sentence, so
//! [`next_sentence`](SentenceSource::next_sentence) yields nothing for it
//! and [`parse`] has no sentence to return; `next_line` on the two
//! sources and on [`Parser`], and [`parse_line`], yield it as a [`Line`].
//! Generic code pulls lines through [`LineSource`]:
//!
//! ```
//! use marlin_nmea_envelope::{Line, Streaming};
//!
//! let mut parser = Streaming::new();
//! // A lone TAG block run (`*4F` is the XOR of `g:1-2-7,s:r1`), then a
//! // sentence with a TAG block of its own.
//! parser.feed(b"\\g:1-2-7,s:r1*4F\\\r\n\\g:2-2-7*6A\\$GPGGA,123519*77\r\n");
//!
//! while let Some(line) = parser.next_line() {
//!     match line {
//!         Ok(Line::TagBlocks(run)) => assert_eq!(run.source(), Some(b"r1".as_slice())),
//!         Ok(Line::Sentence(sentence)) => {
//!             assert_eq!(sentence.sentence_type, "GGA");
//!             assert_eq!(sentence.tag_blocks.len(), 1);
//!             // A source links no lines: the source identification was
//!             // sent on the lone run and is not copied to the sentence.
//!             assert_eq!(sentence.tag_blocks.source(), None);
//!         }
//!         Ok(_) => {}
//!         Err(error) => panic!("{error}"),
//!     }
//! }
//! ```
//!
//! # TAG block groups
//!
//! The two lines above are one TAG block group: their `g:` fields link
//! them, and the `s:` of the first is meant for both. A source links no
//! lines. A [`TagBlockGroupAssembler`] does, for a caller that feeds it
//! every line: it holds the lines of a group until the last one arrives
//! and returns them as one [`TagBlockGroup`], which reads `s:` and `c:`
//! across its lines. A line with no `g:` field is answered
//! [`Grouped::NotGrouped`] and stays with the caller, uncopied.
//! [`TagBlocks::grouping`] reads a `g:` field without an assembler.
//!
//! ```
//! use marlin_nmea_envelope::{Grouped, Streaming, TagBlockGroupAssembler};
//!
//! let mut parser = Streaming::new();
//! let mut assembler = TagBlockGroupAssembler::new();
//! parser.feed(b"\\g:1-2-7,s:r1*4F\\\r\n\\g:2-2-7*6A\\$GPGGA,123519*77\r\n");
//!
//! let mut groups = Vec::new();
//! while let Some(line) = parser.next_line() {
//!     let line = line.unwrap();
//!     if let Ok(Grouped::Complete(group)) = assembler.feed(&line) {
//!         groups.push(group);
//!     }
//!     // A fed line can discard an open group: drain after every feed.
//!     while assembler.take_discard().is_some() {}
//! }
//!
//! assert_eq!(groups.len(), 1);
//! assert_eq!(groups[0].len(), 2);
//! assert_eq!(groups[0].source(), Some(b"r1".as_slice()));
//! ```
//!
//! # Examples
//!
//! **One-shot, one sentence per frame — no terminator required:**
//!
//! ```
//! use marlin_nmea_envelope::OneShot;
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
//! use marlin_nmea_envelope::Streaming;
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

mod checksum_policy;
mod error;
mod group;
mod grouping;
mod line;
mod one_shot;
mod parser;
mod sentence;
mod source;
mod streaming;
mod tag_block;

#[cfg(test)]
pub(crate) mod testing;

pub use checksum_policy::ChecksumPolicy;
pub use error::{EnvelopeError, EnvelopeGroupError};
pub use group::{
    DiscardedGroup, GroupDiscardCause, Grouped, TagBlockGroup, TagBlockGroupAssembler,
    DEFAULT_MAX_GROUP_LINES, DEFAULT_MAX_OPEN_GROUPS,
};
pub use grouping::Grouping;
pub use line::Line;
pub use one_shot::OneShot;
pub use sentence::RawSentence;
pub use source::{LineSource, SentenceSource};
pub use streaming::{Streaming, DEFAULT_MAX_BUFFER_SIZE};
pub use tag_block::{TagBlock, TagBlocks};

/// A [`SentenceSource`] whose source mode is chosen at runtime.
///
/// Use this when the source mode is a configuration choice — "if each
/// datagram is one sentence, use one-shot; else use streaming" — and the
/// caller does not want generics in their signatures. `Parser`
/// implements [`SentenceSource`] and [`LineSource`] itself, so anything
/// generic over a source, including the typed parsers in
/// `marlin-nmea-0183` and `marlin-ais`, accepts it in place of
/// [`OneShot`] or [`Streaming`].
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

    /// Set the checksum policy of the active source, which is
    /// [`ChecksumPolicy::Required`] unless set here.
    #[must_use]
    pub fn with_checksum_policy(self, policy: ChecksumPolicy) -> Self {
        match self {
            Self::OneShot(p) => Self::OneShot(p.with_checksum_policy(policy)),
            Self::Streaming(p) => Self::Streaming(p.with_checksum_policy(policy)),
        }
    }

    /// Push raw bytes into the active source. See [`OneShot::feed`] and
    /// [`Streaming::feed`] for the per-mode semantics.
    pub fn feed(&mut self, bytes: &[u8]) {
        match self {
            Self::OneShot(p) => p.feed(bytes),
            Self::Streaming(p) => p.feed(bytes),
        }
    }

    /// Pull the next complete sentence out of the active source. See
    /// [`OneShot::next_sentence`] and [`Streaming::next_sentence`] for
    /// the per-mode semantics.
    pub fn next_sentence(&mut self) -> Option<Result<RawSentence<'_>, EnvelopeError>> {
        match self {
            Self::OneShot(p) => p.next_sentence(),
            Self::Streaming(p) => p.next_sentence(),
        }
    }

    /// Pull the next line out of the active source: a sentence, or a lone
    /// TAG block run, which [`next_sentence`](Self::next_sentence) does
    /// not yield. See [`OneShot::next_line`] and
    /// [`Streaming::next_line`] for the per-mode semantics.
    pub fn next_line(&mut self) -> Option<Result<Line<'_>, EnvelopeError>> {
        match self {
            Self::OneShot(p) => p.next_line(),
            Self::Streaming(p) => p.next_line(),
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

impl LineSource for Parser {
    fn next_line(&mut self) -> Option<Result<Line<'_>, EnvelopeError>> {
        Parser::next_line(self)
    }
}

/// Parse a single complete NMEA 0183 sentence from a byte slice.
///
/// This is a lightweight alternative to [`OneShot`] when the caller has
/// a pre-framed byte slice in hand (e.g. one UDP datagram, or a slice
/// extracted from a log file). It accepts:
///
/// - Optional TAG blocks before the sentence (`\...*hh\`), one or
///   several. The sentence is returned with all of them.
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
/// [`EnvelopeError::MissingStartDelimiter`]; it is the one input a
/// [`OneShot`] with the default checksum policy answers differently,
/// with `None`. [`parse_line`] returns the TAG blocks of such input.
///
/// The checksum is required: this function takes no [`ChecksumPolicy`].
pub fn parse(bytes: &[u8]) -> Result<RawSentence<'_>, EnvelopeError> {
    let stripped = parser::strip_terminator(bytes);
    parser::parse_sentence(stripped, ChecksumPolicy::Required)
}

/// Parse one line from a byte slice: a sentence, as [`parse`] reads it, or
/// a lone TAG block run.
///
/// NMEA 0183 4.10 (7.4.3) allows TAG blocks with no sentence after them.
/// [`parse`] has no sentence to return for such input; this returns the
/// TAG blocks as [`Line::TagBlocks`]. One trailing terminator (`\r\n`,
/// `\n`, or `\r`) is stripped, as [`parse`] strips it.
///
/// # Errors
///
/// For input that is not a lone TAG block run, the [`EnvelopeError`]
/// that [`parse`] gives for the same bytes. Blank input is
/// [`EnvelopeError::MissingStartDelimiter`].
pub fn parse_line(bytes: &[u8]) -> Result<Line<'_>, EnvelopeError> {
    parser::parse_line(parser::strip_terminator(bytes), ChecksumPolicy::Required)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod parser_enum_tests {
    use super::{ChecksumPolicy, EnvelopeError, Line, OneShot, Parser, SentenceSource, Streaming};
    use crate::testing::{build_sentence, build_with_tag, closed_tag_block, concat};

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
    fn parser_enum_next_line_yields_a_lone_run_in_both_modes() {
        // A line end after the run: the streaming mode needs it to tell
        // that the run is lone, the one-shot mode strips it.
        let frame = concat(&[
            &closed_tag_block(b"g:1-2-7"),
            &closed_tag_block(b"c:1577836800"),
            b"\r\n",
        ]);
        for mut parser in [Parser::one_shot(), Parser::streaming()] {
            parser.feed(&frame);

            let Line::TagBlocks(run) = parser.next_line().unwrap().unwrap() else {
                panic!("a lone TAG block run was not yielded as one");
            };
            assert_eq!(run.len(), 2);
            assert_eq!(run.unix_time(), Some(1_577_836_800));
            assert!(parser.next_line().is_none());
        }
    }

    #[test]
    fn parser_enum_next_line_yields_a_sentence_in_both_modes() {
        let frame = build_with_tag(b"s:r1", b"GPGGA,1,2,3");
        for mut parser in [Parser::one_shot(), Parser::streaming()] {
            parser.feed(&frame);

            let Line::Sentence(sentence) = parser.next_line().unwrap().unwrap() else {
                panic!("a sentence was not yielded as one");
            };
            assert_eq!(sentence.sentence_type, "GGA");
            assert_eq!(sentence.tag_blocks.source(), Some(b"r1".as_slice()));
        }
    }

    #[test]
    fn parser_enum_passes_the_checksum_policy_to_its_source_in_both_modes() {
        for mode in [Parser::one_shot, Parser::streaming] {
            let mut required = mode();
            required.feed(b"$GPGGA,1\r\n");
            assert_eq!(
                required.next_sentence(),
                Some(Err(EnvelopeError::MissingChecksumDelimiter))
            );

            let mut optional = mode().with_checksum_policy(ChecksumPolicy::Optional);
            optional.feed(b"$GPGGA,1\r\n");
            let sentence = optional.next_sentence().unwrap().unwrap();
            assert_eq!(sentence.raw, b"$GPGGA,1");
            assert!(!sentence.checksum_ok);
        }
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
mod sentence_source_tests {
    use alloc::{string::String, vec::Vec};

    use super::{EnvelopeError, OneShot, RawSentence, SentenceSource, Streaming};
    use crate::testing::{build_sentence, concat};

    /// What a pull answered, without its borrow: the sentence type, or
    /// the error.
    fn answer(pulled: Result<RawSentence<'_>, EnvelopeError>) -> Result<String, EnvelopeError> {
        pulled.map(|sentence| String::from(sentence.sentence_type))
    }

    /// Every answer `source` gives for `bytes`, fed and pulled through
    /// the trait.
    fn answers_through_the_trait<P>(
        source: &mut P,
        bytes: &[u8],
    ) -> Vec<Result<String, EnvelopeError>>
    where
        P: for<'a> SentenceSource<Item<'a> = RawSentence<'a>>,
    {
        SentenceSource::feed(source, bytes);
        let mut answers = Vec::new();
        while let Some(pulled) = SentenceSource::next_sentence(source) {
            answers.push(answer(pulled));
        }
        answers
    }

    #[test]
    fn one_shot_answers_through_the_trait_as_its_own_methods_do() {
        // A whole sentence, then a frame cut before its checksum.
        let whole = build_sentence(b"GPGGA,1");
        let cut = b"$GPGGA,1";

        let mut inherent = OneShot::new();
        let mut through_trait = OneShot::new();
        for frame in [whole.as_slice(), cut.as_slice()] {
            inherent.feed(frame);
            let mut expected = Vec::new();
            while let Some(pulled) = inherent.next_sentence() {
                expected.push(answer(pulled));
            }

            assert_eq!(expected.len(), 1);
            assert_eq!(
                answers_through_the_trait(&mut through_trait, frame),
                expected
            );
        }
    }

    #[test]
    fn streaming_answers_through_the_trait_as_its_own_methods_do() {
        // Two sentences, a sentence cut before its checksum, and a
        // third sentence.
        let bytes = concat(&[
            &build_sentence(b"GPGGA,1"),
            b"\r\n",
            &build_sentence(b"INHDT,2,T"),
            b"\r\n$GPGGA,3\r\n",
            &build_sentence(b"GPRMC,4"),
            b"\r\n",
        ]);

        let mut inherent = Streaming::new();
        inherent.feed(&bytes);
        let mut expected = Vec::new();
        while let Some(pulled) = inherent.next_sentence() {
            expected.push(answer(pulled));
        }

        assert_eq!(
            expected,
            [
                Ok(String::from("GGA")),
                Ok(String::from("HDT")),
                Err(EnvelopeError::MissingChecksumDelimiter),
                Ok(String::from("RMC")),
            ]
        );
        assert_eq!(
            answers_through_the_trait(&mut Streaming::new(), &bytes),
            expected
        );
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod line_source_tests {
    use alloc::{string::String, vec::Vec};

    use super::{EnvelopeError, Line, LineSource, OneShot, Parser, SentenceSource, Streaming};
    use crate::testing::{build_sentence, build_with_tag, closed_tag_block, concat};

    /// What a pull answered, without its borrow: the kind of line with
    /// the bytes of its TAG block run, or the error.
    fn answer(pulled: Result<Line<'_>, EnvelopeError>) -> Result<String, EnvelopeError> {
        pulled.map(|line| {
            let run = String::from_utf8_lossy(line.tag_blocks().as_bytes()).into_owned();
            match line {
                Line::Sentence(sentence) => {
                    alloc::format!("sentence {} after {run:?}", sentence.sentence_type)
                }
                Line::TagBlocks(_) => alloc::format!("lone run {run:?}"),
            }
        })
    }

    /// Every answer `source` gives for `bytes`, fed and pulled by code
    /// that knows the source only as a [`LineSource`].
    fn answers_through_the_trait<P: LineSource>(
        source: &mut P,
        bytes: &[u8],
    ) -> Vec<Result<String, EnvelopeError>> {
        SentenceSource::feed(source, bytes);
        let mut answers = Vec::new();
        while let Some(pulled) = LineSource::next_line(source) {
            answers.push(answer(pulled));
        }
        answers
    }

    /// A tagged sentence, a sentence with no TAG block, a lone TAG
    /// block run, and a sentence cut before its checksum: one frame
    /// each.
    fn a_frame_of_each_kind() -> [Vec<u8>; 4] {
        [
            build_with_tag(b"s:r1", b"GPGGA,1"),
            build_sentence(b"INHDT,2,T"),
            closed_tag_block(b"g:1-2-7"),
            b"$GPGGA,3".to_vec(),
        ]
    }

    /// What a frame of each kind answers, in the order of the frames.
    fn the_answer_for_each_kind() -> [Result<String, EnvelopeError>; 4] {
        let source_run = String::from_utf8(closed_tag_block(b"s:r1")).unwrap();
        let group_run = String::from_utf8(closed_tag_block(b"g:1-2-7")).unwrap();
        [
            Ok(alloc::format!("sentence GGA after {source_run:?}")),
            Ok(String::from("sentence HDT after \"\"")),
            Ok(alloc::format!("lone run {group_run:?}")),
            Err(EnvelopeError::MissingChecksumDelimiter),
        ]
    }

    /// A frame of each kind as one stream, a line end after each.
    fn a_stream_of_each_kind() -> Vec<u8> {
        let [tagged, untagged, lone, cut] = a_frame_of_each_kind();
        concat(&[
            &tagged, b"\r\n", &untagged, b"\r\n", &lone, b"\r\n", &cut, b"\r\n",
        ])
    }

    #[test]
    fn one_shot_yields_through_line_source_the_lines_its_own_method_yields() {
        let mut inherent = OneShot::new();
        let mut through_trait = OneShot::new();

        for (frame, expected) in a_frame_of_each_kind()
            .iter()
            .zip(the_answer_for_each_kind())
        {
            inherent.feed(frame);
            let own = inherent.next_line().map(answer);
            assert_eq!(own, Some(expected.clone()));
            assert!(inherent.next_line().is_none());

            assert_eq!(
                answers_through_the_trait(&mut through_trait, frame),
                [expected]
            );
        }
    }

    #[test]
    fn streaming_yields_through_line_source_the_lines_its_own_method_yields() {
        let bytes = a_stream_of_each_kind();

        let mut inherent = Streaming::new();
        inherent.feed(&bytes);
        let mut own = Vec::new();
        while let Some(pulled) = inherent.next_line() {
            own.push(answer(pulled));
        }

        assert_eq!(own, the_answer_for_each_kind());
        assert_eq!(
            answers_through_the_trait(&mut Streaming::new(), &bytes),
            the_answer_for_each_kind()
        );
    }

    #[test]
    fn parser_yields_through_line_source_the_lines_its_own_method_yields() {
        let mut inherent = Parser::one_shot();
        let mut through_trait = Parser::one_shot();
        for (frame, expected) in a_frame_of_each_kind()
            .iter()
            .zip(the_answer_for_each_kind())
        {
            inherent.feed(frame);
            let own = inherent.next_line().map(answer);
            assert_eq!(own, Some(expected.clone()));

            assert_eq!(
                answers_through_the_trait(&mut through_trait, frame),
                [expected]
            );
        }

        let bytes = a_stream_of_each_kind();
        let mut inherent = Parser::streaming();
        inherent.feed(&bytes);
        let mut own = Vec::new();
        while let Some(pulled) = inherent.next_line() {
            own.push(answer(pulled));
        }

        assert_eq!(own, the_answer_for_each_kind());
        assert_eq!(
            answers_through_the_trait(&mut Parser::streaming(), &bytes),
            the_answer_for_each_kind()
        );
    }
}

/// `next_line` is an inherent method of each source: this module imports
/// no trait, so it compiles only while that holds.
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod inherent_next_line_tests {
    use super::{Line, OneShot, Parser, Streaming};
    use crate::testing::closed_tag_block;

    #[test]
    fn each_source_yields_a_lone_run_with_no_trait_in_scope() {
        let lone = closed_tag_block(b"g:1-2-7");

        let mut one_shot = OneShot::new();
        one_shot.feed(&lone);
        assert!(matches!(one_shot.next_line(), Some(Ok(Line::TagBlocks(_)))));

        let mut streaming = Streaming::new();
        streaming.feed(&lone);
        streaming.feed(b"\r\n");
        assert!(matches!(
            streaming.next_line(),
            Some(Ok(Line::TagBlocks(_)))
        ));

        let mut parser = Parser::one_shot();
        parser.feed(&lone);
        assert!(matches!(parser.next_line(), Some(Ok(Line::TagBlocks(_)))));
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
    use alloc::vec::Vec;

    use super::{parse, parse_line, EnvelopeError, Line};
    use crate::testing::{
        build_sentence, build_with_bad_tag_checksum, build_with_tag, build_with_wrong_checksum,
        closed_tag_block, closed_tag_block_with_bad_checksum, concat, contents, xor_checksum,
        MALFORMED_TAG_BLOCKS,
    };

    #[test]
    fn parse_and_parse_line_require_the_checksum() {
        assert_eq!(
            parse(b"$GPGGA,1\r\n"),
            Err(EnvelopeError::MissingChecksumDelimiter)
        );
        assert_eq!(
            parse_line(b"$GPGGA,1\r\n"),
            Err(EnvelopeError::MissingChecksumDelimiter)
        );
    }

    #[test]
    fn parse_reads_a_sentence_with_its_tag_block() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1,2,3");
        let sentence = parse(&bytes).unwrap();
        assert_eq!(sentence.sentence_type, "GGA");
        assert_eq!(contents(sentence.tag_blocks), [b"c:1577836800".as_slice()]);
    }

    #[test]
    fn parse_carries_every_tag_block_of_a_run_in_the_order_sent() {
        // As a relay sends it: its own TAG block after the ones that were
        // there, directly before the sentence.
        let relayed = build_with_tag(b"s:relay", b"GPGGA,1,2,3");
        let two = concat(&[&closed_tag_block(b"c:1577836800"), &relayed]);
        let three = concat(&[&closed_tag_block(b"g:1-1-7"), &two]);

        let sentence = parse(&three).unwrap();

        assert_eq!(sentence.sentence_type, "GGA");
        let contents: Vec<&[u8]> = sentence.tag_blocks.iter().map(|t| t.content).collect();
        assert_eq!(
            contents,
            [b"g:1-1-7".as_slice(), b"c:1577836800", b"s:relay"]
        );
    }

    #[test]
    fn parse_judges_the_checksum_of_each_tag_block_of_a_run() {
        let first_mismatches = concat(&[
            &closed_tag_block_with_bad_checksum(b"c:1577836800"),
            &build_with_tag(b"s:relay", b"GPGGA,1,2,3"),
        ]);
        let last_mismatches = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_bad_tag_checksum(b"s:relay", b"GPGGA,1,2,3"),
        ]);
        for (bytes, expected) in [
            (first_mismatches, [false, true]),
            (last_mismatches, [true, false]),
        ] {
            let sentence = parse(&bytes).unwrap();
            let judged: Vec<bool> = sentence.tag_blocks.iter().map(|t| t.checksum_ok).collect();
            assert_eq!(judged, expected);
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
        let tag_block = parse(&bytes).unwrap().tag_blocks.last().unwrap();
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

    // -----------------------------------------------------------------
    // parse_line: a sentence, or a lone TAG block run
    // -----------------------------------------------------------------

    #[test]
    fn parse_line_reads_a_lone_tag_block_run_as_a_line() {
        let one = closed_tag_block(b"c:1577836800");
        let two = concat(&[&closed_tag_block(b"g:1-2-7"), &one]);
        // Its checksum is advisory (ADR-0006), so it is a TAG block still.
        let bad_checksum = closed_tag_block_with_bad_checksum(b"c:1577836800");
        for (bytes, contents) in [
            (one.clone(), [b"c:1577836800".as_slice()].as_slice()),
            (two, &[b"g:1-2-7".as_slice(), b"c:1577836800"]),
            (bad_checksum, &[b"c:1577836800".as_slice()]),
        ] {
            let Line::TagBlocks(run) = parse_line(&bytes).unwrap() else {
                panic!("a lone TAG block run did not parse as one");
            };
            let found: Vec<&[u8]> = run.iter().map(|t| t.content).collect();
            assert_eq!(found, contents);
        }
    }

    #[test]
    fn parse_line_strips_one_terminator_from_a_lone_tag_block_run() {
        let run_bytes = closed_tag_block(b"c:1577836800");
        for terminator in [b"\r\n".as_slice(), b"\n", b"\r"] {
            let bytes = concat(&[&run_bytes, terminator]);
            let Line::TagBlocks(run) = parse_line(&bytes).unwrap() else {
                panic!("a lone TAG block run did not parse as one");
            };
            assert_eq!(run.as_bytes(), run_bytes);
        }
    }

    #[test]
    fn parse_line_reads_a_sentence_as_parse_does() {
        let relayed = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_tag(b"s:relay", b"GPGGA,1,2,3"),
        ]);
        for bytes in [build_sentence(b"GPGGA,1,2,3"), relayed] {
            assert_eq!(
                parse_line(&bytes),
                Ok(Line::Sentence(parse(&bytes).unwrap()))
            );
        }
    }

    #[test]
    fn parse_line_gives_the_error_parse_gives_for_a_fault() {
        let good = build_sentence(b"GPGGA,1,2,3");
        let faulty = [
            b"".to_vec(),
            b"\r\n".to_vec(),
            b"garbage".to_vec(),
            build_with_wrong_checksum(b"GPGGA,1,2,3"),
            b"$GPGGA,1,2".to_vec(),
            good[..good.len() - 1].to_vec(),
            concat(&[&closed_tag_block(b"c:1577836800"), b"junk"]),
            concat(&[MALFORMED_TAG_BLOCKS[0], &good]),
            concat(&[&closed_tag_block(b"c:1"), MALFORMED_TAG_BLOCKS[0]]),
        ];
        for bytes in faulty {
            assert_eq!(
                parse_line(&bytes).unwrap_err(),
                parse(&bytes).unwrap_err(),
                "bytes {:?}",
                core::str::from_utf8(&bytes)
            );
        }
    }
}
