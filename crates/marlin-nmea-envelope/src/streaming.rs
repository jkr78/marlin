//! Buffered parser for byte-stream transports (TCP, serial).

use alloc::vec::Vec;

use crate::{parser, EnvelopeError, RawSentence, SentenceSource};

/// Default maximum buffer size (64 KiB).
pub const DEFAULT_MAX_BUFFER_SIZE: usize = 64 * 1024;

/// Compaction trigger: when `cursor` passes `max_size / COMPACT_DIVISOR`,
/// the next [`feed`](SentenceSource::feed) drains consumed bytes. Setting
/// this to `2` means "compact when the cursor is past half of max size";
/// lower values (e.g. `4`) compact sooner at the cost of more memcpy work.
const COMPACT_DIVISOR: usize = 2;

/// Initial capacity used when `max_size` exceeds what most sentences need.
/// Starting at 4 KiB avoids reserving the full 64 KiB up front when most
/// feeds are tiny.
const INITIAL_CAPACITY_HINT: usize = 4096;

/// Streaming NMEA envelope parser for byte-stream transports.
///
/// Maintains an internal buffer, scans it for sentence boundaries (start
/// delimiter + `*hh` ± optional terminator), and yields sentences as they
/// complete. Garbage bytes before a sentence start (or a buffer with no
/// start delimiter at all) are discarded. When the read cursor passes
/// roughly half of the configured maximum buffer size, the buffer is
/// compacted on the next `feed` — this keeps memory bounded without
/// moving the buffer on every call.
///
/// # Unfinished sentences
///
/// A sentence and its TAG block never cross a line end. A CR, LF, `$`,
/// `!` or `\` that arrives before the TAG block closes, before the
/// sentence's `*`, or in place of a checksum digit ends the attempt:
/// [`next_sentence`](SentenceSource::next_sentence) yields one error for
/// it ([`EnvelopeError::MalformedTagBlock`],
/// [`EnvelopeError::MissingChecksumDelimiter`] or
/// [`EnvelopeError::InvalidChecksumDigits`]) and scanning resumes at that
/// byte, so a truncated sentence costs only itself. A TAG block that closes
/// with something other than a sentence, a line end or another TAG block
/// after it yields [`EnvelopeError::MalformedTagBlock`] too.
///
/// A stream that starts inside a TAG block therefore yields one
/// [`EnvelopeError::MalformedTagBlock`] and then the sentence that TAG
/// block belonged to, with [`RawSentence::tag_block`] `None`. When further
/// TAG blocks stand between the cut one and the sentence, each yields the
/// error too, and the sentence still has no TAG block.
///
/// NMEA 0183 reserves those five bytes, so a conforming sentence or TAG
/// block holds none. A non-conforming sentence that holds one of them in
/// a field, or a CR, LF, `$` or `!` in its TAG block's content, is not
/// yielded whole here, although [`OneShot`](crate::OneShot) and
/// [`parse`](crate::parse) accept it: there the frame marks where the
/// sentence ends. A `\` in a TAG block's content closes the TAG block
/// there too.
///
/// A well-formed TAG block that closes before a line end has no sentence,
/// which NMEA 0183 allows: it is skipped without an error. So is one that
/// another TAG block follows. The standard allows several before one
/// sentence; the sentence is yielded with the last of them, since
/// [`RawSentence::tag_block`] holds one.
///
/// If a [`feed`](SentenceSource::feed) call would push the buffer past
/// the configured maximum size, the oldest bytes are discarded to make
/// room for the new bytes and an [`EnvelopeError::BufferOverflow`] is queued
/// for the next [`next_sentence`](SentenceSource::next_sentence) call.
/// Parsing then continues normally.
///
/// The shared nom parser core is reused from the same implementation
/// used by [`OneShot`](crate::OneShot) — there is one parser in this
/// crate, not two.
///
/// Uses a plain `Vec<u8>` for the internal buffer. `bytes::BytesMut` would
/// be a reasonable alternative with slightly cheaper `split_to`, but for
/// typical feed sizes the savings are in the single-digit-percent range
/// and `Vec<u8>`'s simpler API is worth it here.
#[derive(Debug)]
pub struct Streaming {
    buf: Vec<u8>,
    cursor: usize,
    max_size: usize,
    /// Set when a feed call dropped bytes to stay under `max_size`. The
    /// next `next_sentence` consumes it and yields
    /// [`EnvelopeError::BufferOverflow`] before resuming normal scanning.
    pending_overflow: bool,
}

impl Streaming {
    /// Create a parser with the default 64 KiB maximum buffer size.
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_MAX_BUFFER_SIZE)
    }

    /// Create a parser with a specified maximum buffer size.
    ///
    /// The initial allocation is `max_size` or 4 KiB, whichever is
    /// smaller; the buffer grows on demand and will not exceed `max_size`.
    /// If a feed would push the buffer over `max_size`, the oldest bytes
    /// are dropped and an [`EnvelopeError::BufferOverflow`] is emitted on
    /// the next [`next_sentence`](SentenceSource::next_sentence).
    #[must_use]
    pub fn with_capacity(max_size: usize) -> Self {
        let initial = core::cmp::min(max_size, INITIAL_CAPACITY_HINT);
        Self {
            buf: Vec::with_capacity(initial),
            cursor: 0,
            max_size,
            pending_overflow: false,
        }
    }

    /// Discard every buffered byte and any queued
    /// [`EnvelopeError::BufferOverflow`], keeping the allocation and the
    /// maximum buffer size. Returns how many bytes it dropped that
    /// [`next_sentence`](SentenceSource::next_sentence) had not consumed.
    ///
    /// For a caller that feeds one datagram at a time: after pulling every
    /// sentence, `clear` drops what is left, so a truncated datagram never
    /// joins the bytes of the next one. Called then, a count above zero
    /// means the datagram ended in an unfinished attempt, a sentence or a
    /// TAG block that had begun, and the count is that attempt's length.
    /// A whole TAG block with nothing after it is such an attempt: until
    /// a sentence, a line end or another TAG block arrives, the scanner
    /// cannot tell which of them it stands before.
    /// A count of zero does not show the datagram was whole: an attempt
    /// that a line end cut was already yielded as an error, and one that
    /// lost its start to a buffer overflow is not counted.
    ///
    /// Called before every sentence is pulled, `clear` discards the
    /// sentences not yet pulled too, and counts their bytes.
    ///
    /// Only bytes are discarded. A typed parser that wraps this one keeps
    /// its own state: an AIS reassembler keeps its partials, since a
    /// multi-sentence message may span datagrams.
    pub fn clear(&mut self) -> usize {
        let dropped = self.buf.len().saturating_sub(self.cursor);
        self.buf.clear();
        self.cursor = 0;
        self.pending_overflow = false;

        #[cfg(feature = "tracing")]
        if dropped > 0 {
            tracing::debug!(bytes = dropped, "cleared unconsumed bytes");
        }

        dropped
    }

    fn compact(&mut self) {
        if self.cursor == 0 {
            return;
        }
        // drain is O(n) in the tail length; with the half-max threshold,
        // amortised cost per byte of throughput stays O(1).
        self.buf.drain(..self.cursor);
        self.cursor = 0;
    }
}

impl Default for Streaming {
    fn default() -> Self {
        Self::new()
    }
}

impl SentenceSource for Streaming {
    type Item<'a>
        = RawSentence<'a>
    where
        Self: 'a;

    fn feed(&mut self, bytes: &[u8]) {
        if self.cursor > self.max_size.saturating_div(COMPACT_DIVISOR) {
            self.compact();
        }
        let combined = self.buf.len().saturating_add(bytes.len());
        if combined <= self.max_size {
            self.buf.extend_from_slice(bytes);
            return;
        }

        // Overflow path: drop the oldest bytes (buf first, then the front
        // of `bytes`) so the post-feed size equals max_size exactly.
        self.pending_overflow = true;
        let mut to_drop = combined.saturating_sub(self.max_size);

        let from_buf = core::cmp::min(to_drop, self.buf.len());
        if from_buf > 0 {
            self.buf.drain(..from_buf);
            self.cursor = self.cursor.saturating_sub(from_buf);
        }
        to_drop = to_drop.saturating_sub(from_buf);

        let bytes_tail_start = core::cmp::min(to_drop, bytes.len());
        let tail = bytes.get(bytes_tail_start..).unwrap_or(&[]);
        self.buf.extend_from_slice(tail);

        #[cfg(feature = "tracing")]
        tracing::warn!(
            dropped_from_buf = from_buf,
            dropped_from_feed = bytes_tail_start,
            max_size = self.max_size,
            "streaming buffer overflowed; oldest bytes discarded"
        );
    }

    fn next_sentence(&mut self) -> Option<Result<Self::Item<'_>, EnvelopeError>> {
        if self.pending_overflow {
            self.pending_overflow = false;
            return Some(Err(EnvelopeError::BufferOverflow));
        }

        loop {
            match scan(&self.buf, self.cursor) {
                ScanResult::NoneYet => {
                    #[cfg(feature = "tracing")]
                    {
                        let discarded = self.buf.len().saturating_sub(self.cursor);
                        if discarded > 0 {
                            tracing::debug!(
                                bytes = discarded,
                                "discarded trailing garbage (no start delimiter)"
                            );
                        }
                    }
                    self.cursor = self.buf.len();
                    return None;
                }
                ScanResult::NeedMore { start } => {
                    trace_garbage_before(start.saturating_sub(self.cursor));
                    self.cursor = start;
                    return None;
                }
                ScanResult::Abandoned {
                    start,
                    resume_at,
                    error,
                } => {
                    trace_garbage_before(start.saturating_sub(self.cursor));
                    self.cursor = resume_at;
                    return Some(Err(error));
                }
                ScanResult::SkippedTagBlock { start, resume_at } => {
                    // Nothing to yield for it: scan on from the byte after.
                    trace_garbage_before(start.saturating_sub(self.cursor));
                    #[cfg(feature = "tracing")]
                    tracing::debug!(
                        bytes = resume_at.saturating_sub(start),
                        "skipped a TAG block that no sentence follows directly"
                    );
                    self.cursor = resume_at;
                }
                ScanResult::Complete {
                    start,
                    body_end,
                    consume_end,
                } => {
                    trace_garbage_before(start.saturating_sub(self.cursor));
                    self.cursor = consume_end;
                    let slice = self.buf.get(start..body_end).unwrap_or(&[]);
                    return Some(parser::parse_sentence(slice));
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ScanResult {
    /// `buf[from..]` contains no `$`, `!` or `\`, so no attempt begins.
    NoneYet,
    /// An attempt began at `start` and is unfinished: the buffer ends
    /// before the TAG block's closing `\`, the sentence's `*` or the second
    /// checksum digit, and no byte has ended the attempt. The cursor should
    /// sit on `start`.
    NeedMore { start: usize },
    /// The attempt that began at `start` cannot complete: a byte that
    /// [`ends_attempt`] came first, or a closed TAG block was followed by
    /// something other than `$`, `!`, a line end or another TAG block, or
    /// was malformed and had no sentence after it. The caller yields
    /// `error` and scans again from `resume_at`, the byte that ended the
    /// attempt.
    Abandoned {
        start: usize,
        resume_at: usize,
        error: EnvelopeError,
    },
    /// A well-formed TAG block occupies `buf[start..resume_at]`, and a
    /// line end or the `\` of another TAG block follows it. NMEA 0183
    /// allows a TAG block with no sentence after it, and several before
    /// one sentence; a sentence carries one TAG block here, the last. The
    /// caller yields nothing and scans again from `resume_at`, the byte
    /// after the TAG block.
    SkippedTagBlock { start: usize, resume_at: usize },
    /// A complete sentence (plus optional TAG block) occupies
    /// `buf[start..body_end]`. `start` points at the `\` of a TAG block
    /// if present, otherwise at the sentence's `$`/`!`. `body_end`
    /// excludes the terminator; `consume_end` extends past it.
    Complete {
        start: usize,
        body_end: usize,
        consume_end: usize,
    },
}

/// Whether `byte` ends an unfinished attempt. NMEA 0183 reserves all five,
/// so a conforming sentence or TAG block holds none of them: a line end
/// means the rest never arrived, and `$`, `!` or `\` opens the next attempt.
fn ends_attempt(byte: u8) -> bool {
    matches!(byte, b'\r' | b'\n' | b'$' | b'!' | b'\\')
}

/// Index of the first byte at or after `from` that is `wanted` or that
/// [`ends_attempt`]; `None` when the buffer holds neither yet.
fn find_stop(buf: &[u8], from: usize, wanted: u8) -> Option<usize> {
    let offset = buf
        .get(from..)?
        .iter()
        .position(|&b| b == wanted || ends_attempt(b))?;
    Some(from.saturating_add(offset))
}

fn scan(buf: &[u8], from: usize) -> ScanResult {
    let tail = buf.get(from..).unwrap_or(&[]);
    let Some(offset) = tail.iter().position(|&b| matches!(b, b'\\' | b'$' | b'!')) else {
        return ScanResult::NoneYet;
    };
    let start = from.saturating_add(offset);
    let abandoned = |resume_at, error| ScanResult::Abandoned {
        start,
        resume_at,
        error,
    };

    // If the attempt begins with '\', step past the TAG block to locate
    // the sentence start. The TAG block's own '*' would otherwise be
    // mistaken for the sentence's checksum delimiter.
    let sentence_start = if buf.get(start) == Some(&b'\\') {
        let Some(tag_stop) = find_stop(buf, start.saturating_add(1), b'\\') else {
            return ScanResult::NeedMore { start };
        };
        if buf.get(tag_stop) != Some(&b'\\') {
            return abandoned(tag_stop, EnvelopeError::MalformedTagBlock);
        }
        tag_stop.saturating_add(1)
    } else {
        start
    };

    // The sentence itself must begin with '$' or '!' at sentence_start.
    match buf.get(sentence_start) {
        Some(&b'$' | &b'!') => {}
        None => return ScanResult::NeedMore { start },
        // A line end after the TAG block: it has no sentence. A backslash:
        // another TAG block follows it. Both are valid when the TAG block
        // itself is well-formed, and neither leaves anything to yield.
        Some(&b'\r' | &b'\n' | &b'\\')
            if parser::holds_only_tag_blocks(buf.get(start..sentence_start).unwrap_or(&[])) =>
        {
            return ScanResult::SkippedTagBlock {
                start,
                resume_at: sentence_start,
            };
        }
        Some(_) => return abandoned(sentence_start, EnvelopeError::MalformedTagBlock),
    }

    // Find the sentence's '*' checksum delimiter.
    let Some(body_stop) = find_stop(buf, sentence_start.saturating_add(1), b'*') else {
        return ScanResult::NeedMore { start };
    };
    if buf.get(body_stop) != Some(&b'*') {
        return abandoned(body_stop, EnvelopeError::MissingChecksumDelimiter);
    }
    let star = body_stop;

    // The two checksum digits. Whether they are hex is the parser's call;
    // here they only must not be a byte that ends the attempt.
    let body_end = star.saturating_add(3);
    for digit in star.saturating_add(1)..body_end {
        match buf.get(digit) {
            None => return ScanResult::NeedMore { start },
            Some(&b) if ends_attempt(b) => {
                return abandoned(digit, EnvelopeError::InvalidChecksumDigits);
            }
            Some(_) => {}
        }
    }

    let consume_end = match buf.get(body_end) {
        Some(&b'\r') if buf.get(body_end.saturating_add(1)) == Some(&b'\n') => {
            body_end.saturating_add(2)
        }
        Some(&b'\r' | &b'\n') => body_end.saturating_add(1),
        _ => body_end,
    };

    ScanResult::Complete {
        start,
        body_end,
        consume_end,
    }
}

/// Report bytes skipped because no sentence or TAG block began in them.
#[cfg_attr(not(feature = "tracing"), allow(unused_variables))]
fn trace_garbage_before(bytes: usize) {
    #[cfg(feature = "tracing")]
    if bytes > 0 {
        tracing::debug!(bytes, "discarded garbage before sentence start");
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod tests {
    use alloc::{borrow::ToOwned, vec::Vec};

    use super::*;
    use crate::testing::{
        build_sentence, build_with_bad_tag_checksum, build_with_delim_and_term,
        build_with_lowercase_checksum, build_with_tag, build_with_tag_and_terminator,
        build_with_terminator, build_with_wrong_checksum, closed_tag_block,
        closed_tag_block_with_bad_checksum, concat, unclosed_tag_block, xor_checksum,
        MALFORMED_TAG_BLOCKS,
    };
    use crate::TagBlock;

    // -----------------------------------------------------------------
    // Slice test (happy path, two sentences in one feed)
    // -----------------------------------------------------------------

    #[test]
    fn streaming_yields_two_sentences_from_one_feed() {
        let s1 = build_sentence(b"GPGGA,123519,4807.038,N");
        let s2 = build_sentence(b"INHDT,100.0,T");
        let combined = concat(&[&s1, &s2]);

        let mut parser = Streaming::new();
        parser.feed(&combined);

        let first = parser.next_sentence().unwrap().unwrap();
        assert_eq!(first.talker, Some(*b"GP"));
        assert_eq!(first.sentence_type, "GGA");
        assert_eq!(first.fields.len(), 3);
        assert_eq!(first.fields[0], b"123519");

        let second = parser.next_sentence().unwrap().unwrap();
        assert_eq!(second.talker, Some(*b"IN"));
        assert_eq!(second.sentence_type, "HDT");

        assert!(parser.next_sentence().is_none());
    }

    // -----------------------------------------------------------------
    // Garbage handling
    // -----------------------------------------------------------------

    #[test]
    fn streaming_discards_garbage_before_sentence_start() {
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let combined = concat(&[b"some garbage bytes before\x00\xff", &sentence]);

        let mut parser = Streaming::new();
        parser.feed(&combined);

        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
        assert_eq!(s.fields.len(), 3);
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_discards_garbage_between_sentences() {
        let s1 = build_sentence(b"GPGGA,A,B");
        let s2 = build_sentence(b"INHDT,99.9,T");
        let combined = concat(&[&s1, b"\r\njunkjunkjunk\r\n", &s2]);

        let mut parser = Streaming::new();
        parser.feed(&combined);

        let first = parser.next_sentence().unwrap().unwrap();
        assert_eq!(first.sentence_type, "GGA");
        let second = parser.next_sentence().unwrap().unwrap();
        assert_eq!(second.sentence_type, "HDT");
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_with_only_garbage_yields_none() {
        let mut parser = Streaming::new();
        parser.feed(b"this buffer never contains a start delimiter");
        assert!(parser.next_sentence().is_none());
    }

    // -----------------------------------------------------------------
    // Fragmentation across feed calls
    // -----------------------------------------------------------------

    #[test]
    fn streaming_yields_sentence_split_across_two_feed_calls() {
        let full = build_sentence(b"GPGGA,123519,4807.038,N,01131.000,E");
        let split_at = full.len() / 2;
        let (head, tail) = full.split_at(split_at);

        let mut parser = Streaming::new();
        parser.feed(head);
        assert!(parser.next_sentence().is_none());
        parser.feed(tail);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
        assert_eq!(s.fields.len(), 5);
    }

    #[test]
    fn streaming_yields_sentence_split_across_many_small_feeds() {
        let full = build_sentence(b"INHDT,123.456,T");

        let mut parser = Streaming::new();
        for chunk in full.chunks(3) {
            parser.feed(chunk);
        }
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "HDT");
    }

    // -----------------------------------------------------------------
    // Terminator variants
    // -----------------------------------------------------------------

    #[test]
    fn streaming_parses_sentences_separated_by_crlf() {
        let s1 = build_with_terminator(b"GPGGA,1,2", b"\r\n");
        let s2 = build_with_terminator(b"INHDT,3.0,T", b"\r\n");
        let combined = concat(&[&s1, &s2]);
        let mut parser = Streaming::new();
        parser.feed(&combined);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "HDT"
        );
    }

    #[test]
    fn streaming_parses_sentences_separated_by_lf_only() {
        let s1 = build_with_terminator(b"GPGGA,a", b"\n");
        let s2 = build_with_terminator(b"INHDT,b,T", b"\n");
        let combined = concat(&[&s1, &s2]);
        let mut parser = Streaming::new();
        parser.feed(&combined);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "HDT"
        );
    }

    #[test]
    fn streaming_parses_sentences_separated_by_cr_only() {
        let s1 = build_with_terminator(b"GPGGA,a", b"\r");
        let s2 = build_with_terminator(b"INHDT,b,T", b"\r");
        let combined = concat(&[&s1, &s2]);
        let mut parser = Streaming::new();
        parser.feed(&combined);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "HDT"
        );
    }

    // -----------------------------------------------------------------
    // Field semantics
    // -----------------------------------------------------------------

    #[test]
    fn streaming_preserves_empty_fields() {
        let bytes = build_sentence(b"GPGGA,A,,,,B,");
        let mut parser = Streaming::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.fields.len(), 6);
        assert_eq!(s.fields[0], b"A");
        assert_eq!(s.fields[1], b"");
        assert_eq!(s.fields[2], b"");
        assert_eq!(s.fields[3], b"");
        assert_eq!(s.fields[4], b"B");
        assert_eq!(s.fields[5], b"");
    }

    // -----------------------------------------------------------------
    // Checksum handling
    // -----------------------------------------------------------------

    #[test]
    fn streaming_accepts_lowercase_hex_checksum() {
        let bytes = build_with_lowercase_checksum(b"GPGGA,1,2");
        let mut parser = Streaming::new();
        parser.feed(&bytes);
        assert!(parser.next_sentence().unwrap().unwrap().checksum_ok);
    }

    #[test]
    fn streaming_yields_error_on_bad_checksum_and_continues_with_next() {
        let bad = build_with_wrong_checksum(b"GPGGA,1,2");
        let good = build_sentence(b"INHDT,99.0,T");
        let combined = concat(&[&bad, b"\r\n", &good]);
        let mut parser = Streaming::new();
        parser.feed(&combined);

        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::ChecksumMismatch { .. }) => {}
            other => panic!("expected ChecksumMismatch, got {other:?}"),
        }
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "HDT");
    }

    // -----------------------------------------------------------------
    // Buffer overflow
    // -----------------------------------------------------------------

    #[test]
    fn streaming_yields_overflow_and_recovers() {
        let sentence = build_sentence(b"GPGGA,1,2,3");
        // Max size small enough that a big flood overflows, but still
        // big enough to contain one sentence afterwards.
        let max = 64;
        assert!(sentence.len() <= max);

        let mut parser = Streaming::with_capacity(max);
        // Feed 200 bytes of garbage — forces overflow.
        let garbage = [b'?'; 200];
        parser.feed(&garbage);

        // First call: the queued overflow error.
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::BufferOverflow) => {}
            other => panic!("expected BufferOverflow, got {other:?}"),
        }

        // After the overflow, the surviving buffer is just more garbage
        // (no '$' ever fed), so next call yields None.
        assert!(parser.next_sentence().is_none());

        // Feed a clean sentence — parser should recover.
        parser.feed(&sentence);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
    }

    #[test]
    fn streaming_overflow_preserves_last_bytes_and_yields_recent_sentence() {
        // When the overflow drop crosses into the feed itself, only the
        // last `max_size` bytes survive. Arrange for the last bytes to
        // contain a complete sentence.
        let sentence = build_sentence(b"GPGGA,x,y,z");
        let pre_garbage = [b'?'; 300];
        let combined = concat(&[&pre_garbage, &sentence]);
        let max = sentence.len().saturating_add(8); // a bit more than the sentence

        let mut parser = Streaming::with_capacity(max);
        parser.feed(&combined);

        // First the overflow signal.
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::BufferOverflow) => {}
            other => panic!("expected BufferOverflow, got {other:?}"),
        }
        // Then the sentence the tail contained.
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
    }

    #[test]
    fn streaming_feed_that_fills_the_buffer_exactly_does_not_overflow() {
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let mut parser = Streaming::with_capacity(sentence.len());
        parser.feed(&sentence);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_overflow_drops_the_oldest_bytes_down_to_the_maximum_size() {
        let sentence = build_sentence(b"INHDT,100.0,T");
        let max = sentence.len() + 4;
        let mut parser = Streaming::with_capacity(max);
        parser.feed(&[b'?'; 10]);
        // 10 buffered + 30 + the sentence: both the buffer and the front of
        // this feed are dropped; the last `max` bytes hold the whole sentence.
        parser.feed(&concat(&[&[b'?'; 30], &sentence]));

        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::BufferOverflow))
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "HDT"
        );
        assert!(parser.next_sentence().is_none());

        // The buffer never holds more than its maximum size.
        let mut parser = Streaming::with_capacity(16);
        parser.feed(&[b'?'; 64]);
        assert_eq!(parser.clear(), 16);
    }

    #[test]
    fn streaming_overflow_keeps_the_buffered_bytes_it_need_not_drop() {
        let dropped = build_sentence(b"GPGGA,1,2,3");
        let kept = build_sentence(b"INHDT,100.0,T");
        let max = dropped.len() + kept.len() + 4;
        let mut parser = Streaming::with_capacity(max);
        parser.feed(&concat(&[&dropped, &kept]));
        // Over the maximum by the first sentence's length: exactly that
        // sentence goes, and the one behind it stays whole.
        let unfinished = concat(&[b"$", &[b'?'; 64][..dropped.len() + 3]]);
        parser.feed(&unfinished);

        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::BufferOverflow))
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "HDT"
        );
        assert!(parser.next_sentence().is_none());
        // The feed opens an attempt, so its bytes stay unconsumed: none
        // of them was dropped in place of an older one.
        assert_eq!(parser.clear(), unfinished.len());
    }

    // -----------------------------------------------------------------
    // Steady-state compaction (verify memory stays bounded)
    // -----------------------------------------------------------------

    #[test]
    fn streaming_stays_bounded_across_many_sentences() {
        let max = 256;
        let mut parser = Streaming::with_capacity(max);
        let sentence = build_sentence(b"GPGGA,1,2,3");
        // Feed enough to dwarf max_size several times over, consuming as
        // we go. No overflow error should ever fire, because compaction
        // keeps the buffer small.
        for _ in 0..200 {
            parser.feed(&sentence);
            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(s.sentence_type, "GGA");
        }
    }

    // -----------------------------------------------------------------
    // Degenerate inputs
    // -----------------------------------------------------------------

    #[test]
    fn streaming_empty_feed_is_a_noop() {
        let mut parser = Streaming::new();
        parser.feed(&[]);
        assert!(parser.next_sentence().is_none());
        parser.feed(&[]);
        assert!(parser.next_sentence().is_none());
    }

    // -----------------------------------------------------------------
    // clear
    // -----------------------------------------------------------------

    #[test]
    fn streaming_clear_keeps_a_truncated_datagram_out_of_the_next_one() {
        let whole = build_sentence(b"GPGGA,1,2,3");
        let truncated = b"$INHDT,100.0";
        let next = build_sentence(b"GPRMC,4,5,6");

        let mut parser = Streaming::new();
        parser.feed(&concat(&[&whole, truncated]));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert!(parser.next_sentence().is_none());

        parser.clear();
        parser.feed(&next);

        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "RMC"
        );
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_clear_between_whole_datagrams_loses_nothing() {
        // Datagrams as senders write them: no line end after the sentence.
        let mut parser = Streaming::new();
        let mut seen = Vec::new();
        for body in [b"GPGGA,1,2,3".as_slice(), b"INHDT,100.0,T"] {
            parser.feed(&build_sentence(body));
            while let Some(result) = parser.next_sentence() {
                seen.push(result.unwrap().sentence_type.to_owned());
            }
            parser.clear();
        }

        assert_eq!(seen, ["GGA", "HDT"]);
    }

    #[test]
    fn streaming_clear_returns_the_length_of_the_unfinished_sentence() {
        let whole = build_sentence(b"GPGGA,1,2,3");
        let truncated = b"$INHDT,100.0";

        let mut parser = Streaming::new();
        parser.feed(&concat(&[b"junk", &whole, truncated]));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert!(parser.next_sentence().is_none());

        assert_eq!(parser.clear(), truncated.len());
    }

    #[test]
    fn streaming_clear_returns_zero_when_nothing_is_left() {
        let mut parser = Streaming::new();
        assert_eq!(parser.clear(), 0, "nothing was fed");

        parser.feed(&concat(&[&build_sentence(b"GPGGA,1,2,3"), b"\r\njunk"]));
        assert!(parser.next_sentence().unwrap().is_ok());
        assert!(parser.next_sentence().is_none());

        assert_eq!(parser.clear(), 0, "every byte was consumed");
        assert_eq!(parser.clear(), 0, "a second clear has nothing to drop");
    }

    #[test]
    fn streaming_clear_counts_sentences_not_yet_pulled() {
        let first = build_sentence(b"GPGGA,1,2,3");
        let second = build_sentence(b"INHDT,100.0,T");

        let mut parser = Streaming::new();
        parser.feed(&concat(&[&first, &second]));
        assert!(parser.next_sentence().unwrap().is_ok());

        assert_eq!(parser.clear(), second.len());
    }

    #[test]
    fn streaming_clear_keeps_the_maximum_buffer_size() {
        let mut parser = Streaming::with_capacity(16);
        parser.feed(b"$GP");
        parser.clear();

        parser.feed(&[b'?'; 64]);

        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::BufferOverflow))
        );
    }

    #[test]
    fn streaming_clear_drops_sentences_not_yet_pulled() {
        let mut parser = Streaming::new();
        parser.feed(&build_sentence(b"GPGGA,1,2,3"));

        parser.clear();

        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_clear_drops_a_queued_overflow() {
        let mut parser = Streaming::with_capacity(16);
        parser.feed(&[b'?'; 64]);

        parser.clear();

        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_clear_does_not_count_junk_before_the_unfinished_sentence() {
        let truncated = b"$INHDT,100.0";
        let mut parser = Streaming::new();
        parser.feed(&concat(&[b"junk", truncated]));
        assert!(parser.next_sentence().is_none());
        assert_eq!(parser.clear(), truncated.len());
    }

    #[test]
    fn streaming_clear_right_after_the_last_sentence_counts_no_terminator() {
        for terminator in [b"\r\n".as_slice(), b"\n", b"\r"] {
            let mut parser = Streaming::new();
            parser.feed(&build_with_terminator(b"GPGGA,1,2,3", terminator));
            assert!(parser.next_sentence().unwrap().is_ok());
            assert_eq!(parser.clear(), 0);
        }
    }

    // -----------------------------------------------------------------
    // TAG block handling (ADR-0006)
    // -----------------------------------------------------------------

    #[test]
    fn streaming_parses_sentence_with_tag_block() {
        let bytes = build_with_tag(b"c:1577836800", b"GPGGA,1,2,3");
        let mut parser = Streaming::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(
            s.tag_block.map(|t| t.content),
            Some(b"c:1577836800".as_slice())
        );
        assert_eq!(s.sentence_type, "GGA");
        assert!(s.raw.starts_with(b"$GPGGA"));
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_yields_an_encapsulation_sentence_with_its_tag_block() {
        // The shape of a tagged AIS line: a TAG block, then `!`.
        let bytes = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_delim_and_term(b'!', b"AIVDM,1,1,,A,x,0", b"\r\n"),
        ]);
        let mut parser = Streaming::new();
        parser.feed(&bytes);

        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.start_delimiter, b'!');
        assert_eq!(
            s.tag_block.map(|t| t.content),
            Some(b"c:1577836800".as_slice())
        );
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_parses_multiple_tagged_sentences_in_one_feed() {
        let s1 = build_with_tag_and_terminator(b"c:1", b"GPGGA,A", b"\r\n");
        let s2 = build_with_tag_and_terminator(b"s:src2", b"INHDT,200.0,T", b"\r\n");
        let combined = concat(&[&s1, &s2]);
        let mut parser = Streaming::new();
        parser.feed(&combined);

        let first = parser.next_sentence().unwrap().unwrap();
        assert_eq!(first.tag_block.map(|t| t.content), Some(b"c:1".as_slice()));
        assert_eq!(first.sentence_type, "GGA");

        let second = parser.next_sentence().unwrap().unwrap();
        assert_eq!(
            second.tag_block.map(|t| t.content),
            Some(b"s:src2".as_slice())
        );
        assert_eq!(second.sentence_type, "HDT");
    }

    #[test]
    fn streaming_accepts_tag_block_with_invalid_tag_checksum() {
        // ADR-0006: a TAG block checksum mismatch is advisory.
        let bytes = build_with_bad_tag_checksum(b"c:999", b"GPGGA,1,2");
        let mut parser = Streaming::new();
        parser.feed(&bytes);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(
            s.tag_block,
            Some(TagBlock {
                content: b"c:999",
                checksum_ok: false,
            })
        );
        assert_eq!(s.sentence_type, "GGA");
    }

    #[test]
    fn streaming_reports_junk_after_a_tag_block_then_yields_next_sentence() {
        // A closed TAG block followed by junk instead of '$' or '!'.
        let good = build_sentence(b"INHDT,0.0,T");
        let bytes = concat(&[&closed_tag_block(b"c:1"), b"garbage-between", &good]);

        let mut parser = Streaming::new();
        parser.feed(&bytes);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        let s = parser.next_sentence().unwrap().unwrap();
        assert!(s.tag_block.is_none());
        assert_eq!(s.sentence_type, "HDT");
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_partial_tag_block_waits_for_closing_backslash() {
        // Half a TAG block — no closing '\'. Streaming must NOT advance
        // past the opening '\' yet; it may still be completed.
        let mut parser = Streaming::new();
        parser.feed(&unclosed_tag_block(b"c:1234567890"));
        assert!(parser.next_sentence().is_none());

        // Now complete the TAG and provide a sentence.
        parser.feed(&concat(&[b"\\", &build_sentence(b"GPGGA,1,2,3")]));
        let s = parser.next_sentence().unwrap().unwrap();
        // tag_block is the content BEFORE the TAG's '*' (the two digits
        // after it are the TAG's own checksum, not part of the content).
        assert_eq!(
            s.tag_block.map(|t| t.content),
            Some(b"c:1234567890".as_slice())
        );
        assert_eq!(s.sentence_type, "GGA");
    }

    // -----------------------------------------------------------------
    // Structurally malformed TAG blocks (surface via parser, in the
    // streaming context)
    // -----------------------------------------------------------------

    #[test]
    fn streaming_malformed_tag_without_star_yields_error() {
        // `\content\` — no '*' inside the TAG block at all. Then a real
        // sentence so the slice is "complete".
        let bytes = concat(&[b"\\content-no-star\\", &build_sentence(b"GPGGA,1")]);

        let mut parser = Streaming::new();
        parser.feed(&bytes);
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::MalformedTagBlock) => {}
            other => panic!("expected MalformedTagBlock, got {other:?}"),
        }
    }

    #[test]
    fn streaming_malformed_tag_with_non_hex_checksum_yields_error() {
        // `\c:1*ZZ\` — bad hex digits in TAG checksum.
        let bytes = concat(&[b"\\c:1*ZZ\\", &build_sentence(b"GPGGA,A")]);

        let mut parser = Streaming::new();
        parser.feed(&bytes);
        match parser.next_sentence().unwrap() {
            Err(EnvelopeError::MalformedTagBlock) => {}
            other => panic!("expected MalformedTagBlock, got {other:?}"),
        }
    }

    #[test]
    fn streaming_malformed_tag_block_directly_before_a_sentence_costs_the_sentence() {
        let good = build_sentence(b"INHDT,99.0,T");
        for malformed in MALFORMED_TAG_BLOCKS {
            let lost = build_with_terminator(b"GPGGA,1", b"\r\n");
            let mut parser = Streaming::new();
            parser.feed(&concat(&[malformed, &lost, &good]));

            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MalformedTagBlock
            );
            assert_eq!(
                parser.next_sentence().unwrap().unwrap().sentence_type,
                "HDT"
            );
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_single_byte_feeds_eventually_yield_sentence() {
        let full = build_sentence(b"GPGGA,1,2");
        let mut parser = Streaming::new();
        for b in &full {
            parser.feed(core::slice::from_ref(b));
        }
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.sentence_type, "GGA");
    }

    // -----------------------------------------------------------------
    // An unfinished attempt ends at CR, LF, '$', '!' or '\'
    // -----------------------------------------------------------------

    #[test]
    fn streaming_cut_anywhere_in_first_tagged_sentence_yields_every_later_one() {
        let first =
            build_with_tag_and_terminator(b"c:1577836800,s:st1", b"AIVDM,1,1,,A,x,0", b"\r\n");
        let second = build_with_tag_and_terminator(b"c:1577836801", b"GPGGA,1,2", b"\r\n");
        let third = build_with_tag_and_terminator(b"c:1577836802", b"INHDT,3.0,T", b"\r\n");
        let stream = concat(&[&first, &second, &third]);

        for cut in 0..first.len() {
            let mut parser = Streaming::new();
            parser.feed(&stream[cut..]);

            let mut later = Vec::new();
            while let Some(result) = parser.next_sentence() {
                match result {
                    Ok(s) if s.sentence_type != "VDM" => {
                        later.push((
                            s.tag_block.map(|t| t.content.to_vec()),
                            s.sentence_type.to_owned(),
                        ));
                    }
                    _ => {}
                }
            }
            assert_eq!(
                later,
                [
                    (Some(b"c:1577836801".to_vec()), "GGA".to_owned()),
                    (Some(b"c:1577836802".to_vec()), "HDT".to_owned()),
                ],
                "stream cut at byte {cut}"
            );
        }
    }

    #[test]
    fn streaming_started_inside_tag_block_reports_it_then_yields_sentence_untagged() {
        for delimiter in *b"$!" {
            let sentence = build_with_delim_and_term(delimiter, b"GPGGA,1,2", b"\r\n");
            let stream = concat(&[&closed_tag_block(b"c:1577836800"), &sentence]);
            // Past the opening backslash, before the closing one.
            let inside_tag_block = 9;

            let mut parser = Streaming::new();
            parser.feed(&stream[inside_tag_block..]);

            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MalformedTagBlock
            );
            let s = parser.next_sentence().unwrap().unwrap();
            assert!(s.tag_block.is_none());
            assert_eq!(s.start_delimiter, delimiter);
            assert_eq!(s.sentence_type, "GGA");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_started_inside_the_first_of_two_tag_blocks_yields_the_sentence_untagged() {
        let stream = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_tag_and_terminator(b"s:relay", b"INHDT,99.0,T", b"\r\n"),
        ]);
        // Past the opening backslash of the first TAG block, before its
        // closing one.
        let inside_first_tag_block = 9;

        let mut parser = Streaming::new();
        parser.feed(&stream[inside_first_tag_block..]);

        // One error for the cut TAG block, one for the TAG block after it.
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        let s = parser.next_sentence().unwrap().unwrap();
        assert!(s.tag_block.is_none());
        assert_eq!(s.sentence_type, "HDT");
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_truncated_sentence_ends_at_a_line_end() {
        let good = build_sentence(b"INHDT,99.0,T");
        for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
            // The text after the line end has a '*': a search that crossed
            // the line end would take it as the checksum delimiter.
            let combined = concat(&[b"$GPGGA,1,2", line_end, b"noise*00", line_end, &good]);
            let mut parser = Streaming::new();
            parser.feed(&combined);

            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MissingChecksumDelimiter
            );
            assert_eq!(
                parser.next_sentence().unwrap().unwrap().sentence_type,
                "HDT"
            );
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_truncated_sentence_ends_at_the_next_sentence_or_tag_block() {
        // No line end between the truncated sentence and the next one.
        let nexts = [
            (build_sentence(b"INHDT,99.0,T"), None),
            (build_with_delim_and_term(b'!', b"INHDT,99.0,T", b""), None),
            (
                build_with_tag(b"c:7", b"INHDT,99.0,T"),
                Some(b"c:7".as_slice()),
            ),
        ];
        for (next, tag_block) in nexts {
            let combined = concat(&[b"!AIVDM,1,1", &next]);
            let mut parser = Streaming::new();
            parser.feed(&combined);

            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MissingChecksumDelimiter
            );
            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(s.tag_block.map(|t| t.content), tag_block);
            assert_eq!(s.sentence_type, "HDT");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_unclosed_tag_block_ends_at_a_line_end() {
        let tagged = build_with_tag(b"c:7", b"INHDT,99.0,T");
        for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
            // The next sentence is tagged: a search that crossed the line
            // end would take its opening backslash as the closing one.
            let combined = concat(&[&unclosed_tag_block(b"c:1"), line_end, &tagged]);
            let mut parser = Streaming::new();
            parser.feed(&combined);

            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MalformedTagBlock
            );
            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:7".as_slice()));
            assert_eq!(s.sentence_type, "HDT");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_truncated_tagged_sentence_yields_one_error() {
        let tagged = build_with_tag(b"c:1", b"GPGGA,1,2");
        // Drop the sentence's last field and its checksum.
        let truncated = &tagged[..tagged.len() - b",2*hh".len()];
        let good = build_sentence(b"INHDT,99.0,T");
        let combined = concat(&[truncated, b"\r\n", &good]);
        let mut parser = Streaming::new();
        parser.feed(&combined);

        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MissingChecksumDelimiter
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "HDT"
        );
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_checksum_digits_never_take_a_byte_that_ends_the_attempt() {
        let good = build_sentence(b"INHDT,99.0,T");
        // With no separator the next '$' sits in a digit position; with a
        // CR the '$' follows it at once (CR-only terminators).
        for cut_after in [b"$GPGGA,1*".as_slice(), b"$GPGGA,1*5"] {
            for separator in [b"".as_slice(), b"\r"] {
                let combined = concat(&[cut_after, separator, &good]);
                let mut parser = Streaming::new();
                parser.feed(&combined);

                assert_eq!(
                    parser.next_sentence().unwrap().unwrap_err(),
                    EnvelopeError::InvalidChecksumDigits
                );
                assert_eq!(
                    parser.next_sentence().unwrap().unwrap().sentence_type,
                    "HDT"
                );
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    #[test]
    fn streaming_checksum_digit_place_ends_at_a_bang_and_at_a_backslash() {
        let nexts = [
            (build_with_delim_and_term(b'!', b"INHDT,99.0,T", b""), None),
            (
                build_with_tag(b"c:7", b"INHDT,99.0,T"),
                Some(b"c:7".as_slice()),
            ),
        ];
        for cut_after in [b"$GPGGA,1*".as_slice(), b"$GPGGA,1*5"] {
            for (next, tag_block) in &nexts {
                let mut parser = Streaming::new();
                parser.feed(&concat(&[cut_after, next]));

                assert_eq!(
                    parser.next_sentence().unwrap().unwrap_err(),
                    EnvelopeError::InvalidChecksumDigits
                );
                let s = parser.next_sentence().unwrap().unwrap();
                assert_eq!(s.tag_block.map(|t| t.content), *tag_block);
                assert_eq!(s.sentence_type, "HDT");
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    #[test]
    fn streaming_line_end_in_a_checksum_digit_place_ends_the_attempt_at_once() {
        for line_end in [b"\r".as_slice(), b"\n"] {
            let mut parser = Streaming::new();
            parser.feed(&concat(&[b"$GPGGA,1*", line_end]));
            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::InvalidChecksumDigits
            );
        }
    }

    #[test]
    fn streaming_waits_for_the_second_checksum_digit() {
        let whole = build_sentence(b"GPGGA,1,2");
        let (all_but_the_last_digit, last_digit) = whole.split_at(whole.len() - 1);

        let mut parser = Streaming::new();
        parser.feed(all_but_the_last_digit);
        assert!(parser.next_sentence().is_none());
        parser.feed(last_digit);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
    }

    #[test]
    fn streaming_lone_start_byte_before_an_ending_byte_is_one_error() {
        let good = build_sentence(b"INHDT,99.0,T");
        for lone in [b"$".as_slice(), b"!"] {
            for separator in [b"".as_slice(), b"\r\n"] {
                let mut parser = Streaming::new();
                parser.feed(&concat(&[lone, separator, &good]));

                assert_eq!(
                    parser.next_sentence().unwrap().unwrap_err(),
                    EnvelopeError::MissingChecksumDelimiter
                );
                assert_eq!(
                    parser.next_sentence().unwrap().unwrap().sentence_type,
                    "HDT"
                );
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    #[test]
    fn streaming_unfinished_attempt_without_an_ending_byte_waits() {
        let mut parser = Streaming::new();
        parser.feed(b"$GPGGA,1,2");
        assert!(parser.next_sentence().is_none());
        parser.feed(b"*");
        assert!(parser.next_sentence().is_none());

        let checksum = xor_checksum(b"GPGGA,1,2");
        parser.feed(alloc::format!("{checksum:02X}").as_bytes());
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
    }

    // -----------------------------------------------------------------
    // A TAG block with no sentence after it is valid
    // -----------------------------------------------------------------

    #[test]
    fn streaming_skips_a_tag_block_followed_by_a_line_end() {
        let tagged = build_with_tag(b"c:7", b"INHDT,99.0,T");
        let good = closed_tag_block(b"c:1");
        // Its checksum is advisory (ADR-0006), so it is a TAG block still.
        let bad_checksum = closed_tag_block_with_bad_checksum(b"c:1");

        for tag_block in [good.as_slice(), &bad_checksum] {
            for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
                let combined = concat(&[tag_block, line_end, &tagged]);
                let mut parser = Streaming::new();
                parser.feed(&combined);

                // No error for the TAG block, and the sentence has its
                // own: the line end broke the link to the first one.
                let s = parser.next_sentence().unwrap().unwrap();
                assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:7".as_slice()));
                assert_eq!(s.sentence_type, "HDT");
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    #[test]
    fn streaming_tag_block_at_the_end_of_the_buffer_waits_for_what_follows() {
        let sentence = build_sentence(b"INHDT,99.0,T");

        // A line end follows: the TAG block stands alone and is skipped.
        let mut parser = Streaming::new();
        parser.feed(&closed_tag_block(b"c:1"));
        assert!(parser.next_sentence().is_none());
        parser.feed(b"\r\n");
        assert!(parser.next_sentence().is_none());
        parser.feed(&sentence);
        let s = parser.next_sentence().unwrap().unwrap();
        assert!(s.tag_block.is_none());

        // Its sentence follows: the two are one tagged sentence.
        let mut parser = Streaming::new();
        parser.feed(&closed_tag_block(b"c:1"));
        assert!(parser.next_sentence().is_none());
        parser.feed(&sentence);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:1".as_slice()));
    }

    #[test]
    fn streaming_malformed_tag_block_before_a_line_end_is_an_error() {
        let tagged = build_with_tag(b"c:7", b"INHDT,99.0,T");
        for malformed in MALFORMED_TAG_BLOCKS {
            for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
                let combined = concat(&[malformed, line_end, &tagged]);
                let mut parser = Streaming::new();
                parser.feed(&combined);

                assert_eq!(
                    parser.next_sentence().unwrap().unwrap_err(),
                    EnvelopeError::MalformedTagBlock
                );
                let s = parser.next_sentence().unwrap().unwrap();
                assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:7".as_slice()));
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    // -----------------------------------------------------------------
    // Several TAG blocks before a sentence or a line end are valid
    // -----------------------------------------------------------------

    #[test]
    fn streaming_yields_a_sentence_after_several_tag_blocks_with_the_last_one() {
        // As a relay sends it: its own TAG block after the one that was
        // there, directly before the sentence.
        let relayed = build_with_tag(b"s:relay", b"INHDT,99.0,T");
        let two = concat(&[&closed_tag_block(b"c:1577836800"), &relayed]);
        let three = concat(&[&closed_tag_block(b"g:1-1-7"), &two]);
        // Its checksum is advisory (ADR-0006), so it is a TAG block still.
        let bad_checksum = concat(&[
            &closed_tag_block_with_bad_checksum(b"c:1577836800"),
            &relayed,
        ]);

        for line in [two, three, bad_checksum] {
            let mut parser = Streaming::new();
            parser.feed(&line);

            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(s.tag_block.map(|t| t.content), Some(b"s:relay".as_slice()));
            assert_eq!(s.sentence_type, "HDT");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_skips_several_tag_blocks_followed_by_a_line_end() {
        let tagged = build_with_tag(b"c:7", b"INHDT,99.0,T");
        let two = concat(&[&closed_tag_block(b"g:1-2-7"), &closed_tag_block(b"c:1")]);
        let three = concat(&[&closed_tag_block(b"n:4"), &two]);

        for tag_blocks in [two.as_slice(), &three] {
            for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
                let combined = concat(&[tag_blocks, line_end, &tagged]);
                let mut parser = Streaming::new();
                parser.feed(&combined);

                let s = parser.next_sentence().unwrap().unwrap();
                assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:7".as_slice()));
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    #[test]
    fn streaming_skips_tag_blocks_that_do_not_start_at_the_cursor() {
        // After a TAG block and its line end the cursor rests on the line
        // end, and junk does not move it either: the TAG blocks to skip
        // then start further on in the buffer.
        let relayed = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_tag(b"s:relay", b"INHDT,99.0,T"),
        ]);
        let alone = closed_tag_block(b"g:1-2-7");
        let before_cases = [
            concat(&[&alone, b"\r"]),
            concat(&[&alone, b"\n"]),
            concat(&[&alone, b"\r\n"]),
            b"junk".to_vec(),
        ];

        for before in before_cases {
            let mut parser = Streaming::new();
            parser.feed(&concat(&[&before, &relayed]));

            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(s.tag_block.map(|t| t.content), Some(b"s:relay".as_slice()));
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_malformed_tag_block_before_another_is_an_error() {
        let tagged = build_with_tag(b"c:7", b"INHDT,99.0,T");
        for malformed in MALFORMED_TAG_BLOCKS {
            let mut parser = Streaming::new();
            parser.feed(&concat(&[malformed, &tagged]));

            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MalformedTagBlock
            );
            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(s.tag_block.map(|t| t.content), Some(b"c:7".as_slice()));
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_tag_block_then_a_lone_backslash_is_one_error() {
        // The TAG block is skipped; the backslash after it opens a TAG
        // block that the line end cuts.
        let good = build_sentence(b"INHDT,99.0,T");
        let combined = concat(&[&closed_tag_block(b"c:1"), b"\\\r\n", &good]);
        let mut parser = Streaming::new();
        parser.feed(&combined);

        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        let s = parser.next_sentence().unwrap().unwrap();
        assert!(s.tag_block.is_none());
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_tag_block_fed_alone_joins_the_tag_block_and_sentence_fed_next() {
        let mut parser = Streaming::new();
        parser.feed(&closed_tag_block(b"c:1577836800"));
        assert!(parser.next_sentence().is_none());

        parser.feed(&build_with_tag(b"s:relay", b"INHDT,99.0,T"));
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.tag_block.map(|t| t.content), Some(b"s:relay".as_slice()));
        assert!(parser.next_sentence().is_none());
    }
}
