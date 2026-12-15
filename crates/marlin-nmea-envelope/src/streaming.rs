//! The streaming sentence source, for byte-stream transports (TCP, serial).

use alloc::vec::Vec;
use core::ops::Range;

use crate::{parser, ChecksumPolicy, EnvelopeError, Line, LineSource, RawSentence, SentenceSource};

/// Default maximum line length (4096 bytes).
pub const DEFAULT_MAX_LINE_LEN: usize = 4096;

/// Compaction trigger: when the consumed bytes are more than
/// `1 / COMPACT_DIVISOR` of the buffer, the next
/// [`feed`](Streaming::feed) drains them. Setting this to `2` means
/// "compact when more than half the buffer is consumed", so a compaction
/// moves fewer bytes than it releases; higher values (e.g. `4`) compact
/// sooner at the cost of more memcpy work.
const COMPACT_DIVISOR: usize = 2;

/// Initial capacity of the buffer. A caller that pulls after every feed
/// holds about one feed, so 4 KiB serves most of them with no growth.
const INITIAL_CAPACITY: usize = 4096;

/// The streaming sentence source, for byte-stream transports.
///
/// Maintains an internal buffer, scans it for sentence boundaries (start
/// delimiter + `*hh` ± optional terminator), and yields sentences as they
/// complete. Garbage bytes before a sentence start (or a buffer with no
/// start delimiter at all) are skipped. The buffer holds every byte fed
/// until a pull has stepped past it; [`feed`](Self::feed) releases the
/// consumed bytes once they are more than half of the buffer, so it
/// does not move the buffer on every call.
///
/// # Unfinished sentences
///
/// A sentence and its TAG block never cross a line end. A CR, LF, `$`,
/// `!` or `\` that arrives before the TAG block closes, before the
/// sentence's `*`, or in place of a checksum digit ends the attempt:
/// [`next_sentence`](Self::next_sentence) yields one error for
/// it ([`EnvelopeError::MalformedTagBlock`],
/// [`EnvelopeError::MissingChecksumDelimiter`] or
/// [`EnvelopeError::InvalidChecksumDigits`]) and scanning resumes at that
/// byte, so a truncated sentence costs only itself. A TAG block that closes
/// with something other than a sentence, a line end or another TAG block
/// after it yields [`EnvelopeError::MalformedTagBlock`] too.
///
/// That is the default checksum policy. With
/// [`ChecksumPolicy::Optional`], set by
/// [`with_checksum_policy`](Self::with_checksum_policy), a line end
/// before the sentence's `*` is no fault: [`ChecksumPolicy::Optional`]
/// says what is yielded then.
///
/// A stream that starts inside a TAG block therefore yields one
/// [`EnvelopeError::MalformedTagBlock`] for it, and scanning resumes
/// with what stood after it. That is the sentence, yielded with
/// [`RawSentence::tag_blocks`] empty, or the rest of its TAG block run:
/// two backslashes with nothing between them, followed by TAG block
/// content, are read as the end of one TAG block and the start of the
/// next. The rest of the run is read as any run is, so the sentence is
/// yielded with it, and a fault in it is a fault in a run.
///
/// NMEA 0183 reserves those five bytes, so a conforming sentence or TAG
/// block holds none. A non-conforming sentence that holds one of them in
/// a field, or a CR, LF, `$` or `!` in its TAG block's content, is not
/// yielded whole here, although [`OneShot`](crate::OneShot) and
/// [`parse`](crate::parse) accept it: there the frame marks where the
/// sentence ends. A `\` in a TAG block's content closes the TAG block
/// there too.
///
/// # TAG block runs
///
/// NMEA 0183 allows several TAG blocks before one sentence. They are one
/// TAG block run, and the sentence is yielded with all of them, in
/// [`RawSentence::tag_blocks`].
///
/// A well-formed run that closes before a line end has no sentence, which
/// NMEA 0183 allows too. [`next_line`](Self::next_line) yields it;
/// [`next_sentence`](Self::next_sentence) skips it without an
/// error. At the end of the buffer a run waits for what follows it.
///
/// A fault in a run yields one [`EnvelopeError::MalformedTagBlock`], for
/// the faulty TAG block and for the well-formed ones before it in the
/// run, which are not yielded. What stands after the faulty TAG block
/// decides the rest:
///
/// - the sentence: it is lost with the fault;
/// - another TAG block: scanning resumes there, so the sentence is
///   yielded with the TAG blocks after the fault, and when a line end
///   follows those instead, they are a lone run;
/// - anything else: scanning resumes at that byte, and a sentence that
///   starts there has no TAG block. One exception: when the faulty TAG
///   block is two backslashes with nothing between them and TAG block
///   content follows, scanning resumes at the second backslash, which
///   opens the next TAG block.
///
/// So a sentence or a lone run that directly follows a
/// `MalformedTagBlock` may hold only the end of the run it was sent
/// with.
///
/// # Maximum line length
///
/// A line is at most [`max_line_len`](Self::max_line_len) bytes long,
/// counted from its first byte, which is the first backslash of its TAG
/// block run or else the sentence's start byte, to its last. The line
/// end is not counted. An attempt that has not ended within that many
/// bytes yields one [`EnvelopeError::LineTooLong`], whether or not the
/// rest of it has arrived, and scanning resumes at the first byte past
/// the maximum. The rest of the line is skipped there as the bytes
/// between lines are, up to the next `$`, `!` or `\`. When that byte is
/// the backslash that closes a TAG block of the line, what follows is
/// read as a stream that starts inside a TAG block is.
///
/// Bytes that begin no attempt are not counted, however many they are.
///
/// The maximum bounds a line and nothing else. [`feed`](Self::feed)
/// keeps every byte it is given, so what a stream yields does not depend
/// on how it is split into feeds, nor on when the pulls come. A byte is
/// consumed once a pull has stepped past it: it was yielded in a line,
/// reported in a fault, or skipped. The buffer holds the unconsumed
/// bytes, and the consumed ones until a feed releases them, which are
/// never more than the unconsumed were at that feed. For a caller that
/// pulls until `None` after every feed, the unconsumed bytes are one
/// unfinished attempt and one feed at most; a caller that feeds without
/// pulling holds all it has fed.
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
    max_line_len: usize,
    checksum_policy: ChecksumPolicy,
}

impl Streaming {
    /// Create a source with the default maximum line length,
    /// [`DEFAULT_MAX_LINE_LEN`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(INITIAL_CAPACITY),
            cursor: 0,
            max_line_len: DEFAULT_MAX_LINE_LEN,
            checksum_policy: ChecksumPolicy::default(),
        }
    }

    /// Set the [maximum line length](Self#maximum-line-length), which is
    /// [`DEFAULT_MAX_LINE_LEN`] unless set here. It holds for every line
    /// after.
    ///
    /// `usize::MAX` sets no maximum. A maximum shorter than the lines of
    /// the stream makes each of them an [`EnvelopeError::LineTooLong`].
    #[must_use]
    pub fn with_max_line_len(mut self, max_line_len: usize) -> Self {
        self.max_line_len = max_line_len;
        self
    }

    /// Set the checksum policy, which is [`ChecksumPolicy::Required`]
    /// unless set here. It holds for every sentence after.
    #[must_use]
    pub fn with_checksum_policy(mut self, policy: ChecksumPolicy) -> Self {
        self.checksum_policy = policy;
        self
    }

    /// The [maximum line length](Self#maximum-line-length) of this
    /// source, in bytes.
    #[must_use]
    pub fn max_line_len(&self) -> usize {
        self.max_line_len
    }

    /// Append bytes to the buffer, for the next pull to scan.
    ///
    /// Performs no I/O and never panics. Every byte is kept until a pull
    /// has stepped past it, so the buffer grows by what is fed and not
    /// yet pulled. No feed is too large, and none raises an error: a
    /// line that runs past the
    /// [maximum line length](Self#maximum-line-length) is the pull's to
    /// report.
    pub fn feed(&mut self, bytes: &[u8]) {
        if self.cursor > self.buf.len().saturating_div(COMPACT_DIVISOR) {
            self.compact();
        }
        self.buf.extend_from_slice(bytes);
    }

    /// Pull the next sentence out of the buffer.
    ///
    /// - `Some(Ok(sentence))`: a well-formed sentence, with its TAG
    ///   block run.
    /// - `Some(Err(e))`: a malformed or unverifiable sentence, a
    ///   malformed TAG block, or a line past the
    ///   [maximum line length](Self#maximum-line-length); the scan has
    ///   advanced past it and is ready to continue.
    /// - `None`: nothing to yield until more bytes are fed. The buffer
    ///   holds no sentence, or the start of one that has not finished.
    ///
    /// A lone TAG block run holds no sentence and is skipped;
    /// [`next_line`](Self::next_line) yields it.
    ///
    /// The sentence borrows from the buffer, so only one can be held at
    /// a time.
    pub fn next_sentence(&mut self) -> Option<Result<RawSentence<'_>, EnvelopeError>> {
        loop {
            match self.advance()? {
                Err(error) => return Some(Err(error)),
                // No sentence in it: scan on from the byte after.
                Ok(Found::LoneRun(span)) => trace_skipped_run(span.len()),
                Ok(Found::Sentence(span)) => {
                    let slice = self.buf.get(span).unwrap_or(&[]);
                    return Some(parser::parse_sentence(slice, self.checksum_policy));
                }
            }
        }
    }

    /// Drop every buffered byte, keeping the allocation, the maximum line
    /// length and the checksum policy. Returns how many bytes it dropped
    /// that [`next_sentence`](Self::next_sentence) had not consumed.
    ///
    /// For a caller that feeds one datagram at a time: after pulling every
    /// sentence, `clear` drops what is left, so a truncated datagram never
    /// joins the bytes of the next one. Called then, a count above zero
    /// means the datagram ended in an unfinished attempt, a sentence or a
    /// TAG block run that had begun, and the count is that attempt's length.
    /// A whole TAG block run with nothing after it is such an attempt,
    /// counted from its first backslash: until a sentence, a line end or
    /// another TAG block arrives, the scanner cannot tell which of them
    /// it stands before.
    /// A count of zero does not show the datagram was whole: an attempt
    /// that a line end cut was already yielded as an error, and so was
    /// one that ran past the maximum line length.
    /// Under [`ChecksumPolicy::Optional`] a last sentence with no
    /// checksum and no line end after it is an unfinished attempt too,
    /// discarded and counted here. A caller whose datagrams end without
    /// a line end feeds one before the pull to have that sentence.
    ///
    /// Called before every sentence is pulled, `clear` discards the
    /// sentences not yet pulled too, and counts their bytes.
    ///
    /// Only bytes are discarded. A typed parser that wraps this source keeps
    /// its own state: an AIS reassembler keeps its partials, since a
    /// multi-sentence message may span datagrams.
    pub fn clear(&mut self) -> usize {
        let dropped = self.buf.len().saturating_sub(self.cursor);
        self.buf.clear();
        self.cursor = 0;

        #[cfg(feature = "tracing")]
        if dropped > 0 {
            tracing::debug!(bytes = dropped, "cleared unconsumed bytes");
        }

        dropped
    }

    /// Pull the next line out of the buffer: a sentence, as
    /// [`next_sentence`](Self::next_sentence) yields it, or a
    /// lone TAG block run, which `next_sentence` skips.
    ///
    /// The lines and the errors come in the order sent, and they are the
    /// ones `next_sentence` yields, with the lone TAG block runs between
    /// them. A TAG block run is lone once a line end follows its last
    /// backslash; at the end of the buffer it waits for what follows, as
    /// an unfinished sentence does. A lone run is yielded on its own and
    /// is not attached to the sentence after it.
    ///
    /// `None` means there is nothing to yield until more bytes are fed.
    pub fn next_line(&mut self) -> Option<Result<Line<'_>, EnvelopeError>> {
        let found = match self.advance()? {
            Ok(found) => found,
            Err(error) => return Some(Err(error)),
        };
        let slice = self.buf.get(found.span().clone()).unwrap_or(&[]);
        Some(parser::parse_line(slice, self.checksum_policy))
    }

    /// Step past the next line or the next fault in the buffer, and say
    /// where the line stands or what the fault is. `None` when the buffer
    /// holds neither yet. The answer borrows nothing, so a caller can skip
    /// a line and step again.
    fn advance(&mut self) -> Option<Result<Found, EnvelopeError>> {
        match scan(
            &self.buf,
            self.cursor,
            self.checksum_policy,
            self.max_line_len,
        ) {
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
                None
            }
            ScanResult::NeedMore { start } => {
                trace_garbage_before(start.saturating_sub(self.cursor));
                self.cursor = start;
                None
            }
            ScanResult::Abandoned {
                start,
                resume_at,
                error,
            } => {
                trace_garbage_before(start.saturating_sub(self.cursor));
                self.cursor = resume_at;
                Some(Err(error))
            }
            ScanResult::TooLong { start } => {
                trace_garbage_before(start.saturating_sub(self.cursor));
                // A maximum of 0 would leave the cursor on the byte that
                // began the attempt, and every pull would report it again.
                let skipped = core::cmp::max(self.max_line_len, 1);
                self.cursor = start.saturating_add(skipped);

                #[cfg(feature = "tracing")]
                tracing::warn!(
                    max_line_len = self.max_line_len,
                    "line ran past the maximum line length; scanning resumes past the maximum"
                );

                Some(Err(EnvelopeError::LineTooLong {
                    max_line_len: self.max_line_len,
                }))
            }
            ScanResult::Line(found) => {
                trace_garbage_before(found.span().start.saturating_sub(self.cursor));
                self.cursor = past_line_end(&self.buf, found.span().end);
                Some(Ok(found))
            }
        }
    }

    fn compact(&mut self) {
        if self.cursor == 0 {
            return;
        }
        // drain is O(n) in the tail length. The caller compacts when more
        // than half the buffer is consumed, so the tail is shorter than
        // what the drain releases and the amortized cost per byte of
        // throughput stays O(1). A buffer that is consumed whole has no
        // tail to move.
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
        Streaming::feed(self, bytes);
    }

    fn next_sentence(&mut self) -> Option<Result<RawSentence<'_>, EnvelopeError>> {
        Streaming::next_sentence(self)
    }
}

impl LineSource for Streaming {
    fn next_line(&mut self) -> Option<Result<Line<'_>, EnvelopeError>> {
        Streaming::next_line(self)
    }
}

/// A whole line in the buffer, and where it stands, terminator excluded.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    /// A sentence, from the first backslash of its TAG block run if it
    /// has one to its last checksum digit, or to the last byte before
    /// its line end when it has no checksum.
    Sentence(Range<usize>),
    /// A lone TAG block run: well-formed TAG blocks one after another,
    /// with a line end after the last, which NMEA 0183 allows.
    LoneRun(Range<usize>),
}

impl Found {
    fn span(&self) -> &Range<usize> {
        let (Self::Sentence(span) | Self::LoneRun(span)) = self;
        span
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
    /// was malformed and had no sentence directly after it. The caller
    /// yields `error` and scans again from `resume_at`: the byte that
    /// ended the attempt, or the second backslash of an empty pair that
    /// TAG block content follows.
    Abandoned {
        start: usize,
        resume_at: usize,
        error: EnvelopeError,
    },
    /// A whole line stands in the buffer. The caller consumes it and the
    /// line end after it, if one is there.
    Line(Found),
    /// The attempt that began at `start` did not end within the maximum
    /// line length. The caller yields the error and scans again from the
    /// first byte past the maximum.
    TooLong { start: usize },
}

/// Whether `byte` ends an unfinished attempt. NMEA 0183 reserves all five,
/// so a conforming sentence or TAG block holds none of them: a line end
/// means the rest never arrived, and `$`, `!` or `\` opens the next attempt.
/// One line end is no such sign: the one after a sentence with no `*`,
/// where the checksum is optional.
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

/// Find the next attempt at or after `from` and say how it ends, reading
/// no more of it than a line may hold.
///
/// The attempt is read through a window of `max_line_len` bytes and one
/// more: the byte after the longest line, which says whether a TAG block
/// run of that length is lone. An attempt the window does not end is too
/// long, and so is a line that takes the whole window. Bytes past the
/// window are never read, so the answer is the same whether the rest of
/// the attempt has arrived or not.
fn scan(buf: &[u8], from: usize, policy: ChecksumPolicy, max_line_len: usize) -> ScanResult {
    let tail = buf.get(from..).unwrap_or(&[]);
    let Some(offset) = tail.iter().position(|&b| matches!(b, b'\\' | b'$' | b'!')) else {
        return ScanResult::NoneYet;
    };
    let start = from.saturating_add(offset);
    let window_end = core::cmp::min(
        buf.len(),
        start.saturating_add(max_line_len).saturating_add(1),
    );
    let window = buf.get(..window_end).unwrap_or(&[]);
    let window_is_full = window_end.saturating_sub(start) > max_line_len;
    match scan_attempt(window, start, policy) {
        ScanResult::NeedMore { .. } if window_is_full => ScanResult::TooLong { start },
        ScanResult::Line(found) if found.span().len() > max_line_len => {
            ScanResult::TooLong { start }
        }
        result => result,
    }
}

/// Say how the attempt that begins at `start`, with a `$`, `!` or `\`,
/// ends in `buf`.
fn scan_attempt(buf: &[u8], start: usize, policy: ChecksumPolicy) -> ScanResult {
    let abandoned = |resume_at, error| ScanResult::Abandoned {
        start,
        resume_at,
        error,
    };

    // If the attempt begins with a backslash, step past the TAG block
    // run to locate the sentence start. A TAG block's own '*' would
    // otherwise be mistaken for the sentence's checksum delimiter.
    let mut sentence_start = start;
    while buf.get(sentence_start) == Some(&b'\\') {
        let Some(tag_stop) = find_stop(buf, sentence_start.saturating_add(1), b'\\') else {
            return ScanResult::NeedMore { start };
        };
        if buf.get(tag_stop) != Some(&b'\\') {
            return abandoned(tag_stop, EnvelopeError::MalformedTagBlock);
        }
        let after = tag_stop.saturating_add(1);
        let nothing_between = tag_stop == sentence_start.saturating_add(1);
        let well_formed =
            parser::holds_only_tag_blocks(buf.get(sentence_start..after).unwrap_or(&[]));
        match buf.get(after) {
            None => return ScanResult::NeedMore { start },
            // The sentence. A malformed TAG block in its run is the
            // parser's to report, and costs the sentence.
            Some(&b'$' | &b'!') => {}
            // Another TAG block: the run goes on.
            Some(&b'\\') if well_formed => {}
            // A line end: the run has no sentence, which is valid.
            Some(&b'\r' | &b'\n') if well_formed => {
                return ScanResult::Line(Found::LoneRun(start..after));
            }
            // Two backslashes with nothing between them, then content:
            // the first has no TAG block of its own, because the stream
            // started inside that TAG block or holds a backslash too
            // many, and the second opens the next one, so the scan
            // resumes there. A conforming stream holds such a pair only
            // where one TAG block of a run ends and the next begins.
            Some(&next) if nothing_between && !ends_attempt(next) => {
                return abandoned(tag_stop, EnvelopeError::MalformedTagBlock);
            }
            // Junk after the TAG block, or a malformed one with no
            // sentence directly after it. A TAG block that follows starts
            // a run of its own.
            Some(_) => return abandoned(after, EnvelopeError::MalformedTagBlock),
        }
        sentence_start = after;
    }

    // Find the sentence's '*' checksum delimiter.
    let Some(body_stop) = find_stop(buf, sentence_start.saturating_add(1), b'*') else {
        return ScanResult::NeedMore { start };
    };
    if buf.get(body_stop) != Some(&b'*') {
        // A line end before any `*` ends a sentence with no checksum,
        // which is a sentence where the checksum is optional. A start
        // byte there means this sentence never finished, under either
        // policy.
        let at_line_end = matches!(buf.get(body_stop), Some(&b'\r' | &b'\n'));
        let ends_at_a_line_end = match policy {
            ChecksumPolicy::Required => false,
            ChecksumPolicy::Optional => true,
        };
        if at_line_end && ends_at_a_line_end {
            return ScanResult::Line(Found::Sentence(start..body_stop));
        }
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

    ScanResult::Line(Found::Sentence(start..body_end))
}

/// The index after one line end (CRLF, CR or LF) at `at`; `at` itself
/// when no line end stands there.
fn past_line_end(buf: &[u8], at: usize) -> usize {
    match buf.get(at) {
        Some(&b'\r') if buf.get(at.saturating_add(1)) == Some(&b'\n') => at.saturating_add(2),
        Some(&b'\r' | &b'\n') => at.saturating_add(1),
        _ => at,
    }
}

/// Report a lone TAG block run that `next_sentence` stepped past.
#[cfg_attr(not(feature = "tracing"), allow(unused_variables))]
fn trace_skipped_run(bytes: usize) {
    #[cfg(feature = "tracing")]
    tracing::debug!(bytes, "skipped a TAG block run that no sentence follows");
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
    use alloc::{borrow::ToOwned, string::String, vec::Vec};

    use super::*;
    use crate::testing::{
        build_sentence, build_with_bad_tag_checksum, build_with_delim_and_term,
        build_with_lowercase_checksum, build_with_tag, build_with_tag_and_terminator,
        build_with_terminator, build_with_wrong_checksum, closed_tag_block,
        closed_tag_block_with_bad_checksum, concat, contents, unclosed_tag_block, xor_checksum,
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
    // Checksum policy
    // -----------------------------------------------------------------

    #[test]
    fn streaming_with_an_optional_checksum_yields_a_sentence_that_has_none_at_its_line_end() {
        let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);

        // No line end yet: more of the sentence may follow.
        parser.feed(b"$GPGGA,1,2");
        assert!(parser.next_sentence().is_none());

        parser.feed(b",3\r\n");
        let s = parser.next_sentence().unwrap().unwrap();
        assert!(!s.checksum_ok);
        assert_eq!(s.raw, b"$GPGGA,1,2,3");
        assert_eq!(s.talker, Some(*b"GP"));
        assert_eq!(s.sentence_type, "GGA");
        assert_eq!(s.fields, [b"1".as_slice(), b"2", b"3"]);
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_with_an_optional_checksum_ends_a_sentence_at_a_cr_or_an_lf_alone() {
        for line_end in [b"\r\n".as_slice(), b"\n", b"\r"] {
            let stream = concat(&[b"$GPGGA,1", line_end, b"$GPGLL,2", line_end]);
            let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
            parser.feed(&stream);

            let first = parser.next_sentence().unwrap().unwrap();
            assert_eq!(first.raw, b"$GPGGA,1", "line end {line_end:?}");
            let second = parser.next_sentence().unwrap().unwrap();
            assert_eq!(second.raw, b"$GPGLL,2", "line end {line_end:?}");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_reports_a_start_byte_before_any_star_under_both_policies() {
        // No line end stands between the two: the second began before
        // the first ended, so the first is unfinished whatever the policy.
        for policy in [ChecksumPolicy::Required, ChecksumPolicy::Optional] {
            for start_of_next in [
                build_sentence(b"GPGLL,2"),
                build_with_delim_and_term(b'!', b"AIVDM,2", b""),
                build_with_tag(b"s:r1", b"GPGLL,2"),
            ] {
                let stream = concat(&[b"$GPGGA,1", &start_of_next, b"\r\n"]);
                let mut parser = Streaming::new().with_checksum_policy(policy);
                parser.feed(&stream);

                assert!(
                    matches!(
                        parser.next_sentence(),
                        Some(Err(EnvelopeError::MissingChecksumDelimiter))
                    ),
                    "{policy:?}"
                );
                // The scan resumed at the start byte.
                let next = parser.next_sentence().unwrap().unwrap();
                assert_eq!(next.fields, [b"2".as_slice()], "{policy:?}");
                assert!(next.checksum_ok);
            }
        }
    }

    #[test]
    fn streaming_with_an_optional_checksum_loses_a_sentence_with_none_and_no_line_end() {
        let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        parser.feed(b"$GPGGA,1$GPGLL,2\r\n");

        assert!(matches!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::MissingChecksumDelimiter))
        ));
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(s.raw, b"$GPGLL,2");
        assert!(!s.checksum_ok);
    }

    #[test]
    fn streaming_with_an_optional_checksum_reads_each_sentence_by_what_it_has() {
        let with_checksum = build_sentence(b"GPGGA,1");
        let mismatching = build_with_wrong_checksum(b"GPGSA,4");
        let stream = concat(&[
            &with_checksum,
            b"\r\n$GPGLL,2\r\n",
            &mismatching,
            b"\r\n$GPRMC,3*4\r\n",
            &with_checksum,
        ]);
        let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        parser.feed(&stream);

        let first = parser.next_sentence().unwrap().unwrap();
        assert!(first.checksum_ok);
        assert_eq!(first.raw, with_checksum.as_slice());

        let second = parser.next_sentence().unwrap().unwrap();
        assert!(!second.checksum_ok);
        assert_eq!(second.raw, b"$GPGLL,2");

        assert!(matches!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::ChecksumMismatch { .. }))
        ));
        assert!(matches!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::InvalidChecksumDigits))
        ));

        // One with a checksum is whole at its second digit, with no
        // line end after it.
        let last = parser.next_sentence().unwrap().unwrap();
        assert!(last.checksum_ok);
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_with_an_optional_checksum_carries_the_tag_block_run() {
        let stream = concat(&[
            &closed_tag_block(b"s:r1"),
            &closed_tag_block(b"c:1577836800"),
            b"$GPGGA,1,2,3\r\n",
        ]);
        let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        parser.feed(&stream);

        let s = parser.next_sentence().unwrap().unwrap();

        assert!(!s.checksum_ok);
        assert_eq!(s.raw, b"$GPGGA,1,2,3");
        assert_eq!(
            contents(s.tag_blocks),
            [b"s:r1".as_slice(), b"c:1577836800"]
        );
    }

    #[test]
    fn streaming_with_an_optional_checksum_keeps_the_tag_block_checksum_advisory() {
        let stream = concat(&[
            &closed_tag_block_with_bad_checksum(b"s:r1"),
            b"$GPGGA,1,2,3\r\n",
        ]);
        let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        parser.feed(&stream);

        let s = parser.next_sentence().unwrap().unwrap();

        assert!(!s.checksum_ok);
        assert!(!s.tag_blocks.checksums_ok());
        assert_eq!(s.tag_blocks.source(), Some(b"r1".as_slice()));
    }

    #[test]
    fn streaming_next_line_follows_the_checksum_policy() {
        let stream = concat(&[&closed_tag_block(b"c:1577836800"), b"\r\n$GPGGA,1\r\n"]);

        let mut required = Streaming::new();
        required.feed(&stream);
        assert!(matches!(required.next_line(), Some(Ok(Line::TagBlocks(_)))));
        assert!(matches!(
            required.next_line(),
            Some(Err(EnvelopeError::MissingChecksumDelimiter))
        ));

        let mut optional = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        optional.feed(&stream);
        assert!(matches!(optional.next_line(), Some(Ok(Line::TagBlocks(_)))));
        assert!(matches!(
            optional.next_line(),
            Some(Ok(Line::Sentence(s))) if !s.checksum_ok && s.raw == b"$GPGGA,1"
        ));
        assert!(optional.next_line().is_none());
    }

    #[test]
    fn streaming_with_an_optional_checksum_waits_for_a_line_end_within_the_maximum() {
        let mut parser = Streaming::new()
            .with_max_line_len(16)
            .with_checksum_policy(ChecksumPolicy::Optional);

        // A sentence with no checksum and no line end yet.
        parser.feed(b"$GPGGA,1,2,3");
        assert!(parser.next_sentence().is_none());

        // It never ends, and the maximum line length holds.
        parser.feed(b",4,5,6,7,8,9");
        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len: 16 }))
        );
    }

    #[test]
    fn streaming_with_an_optional_checksum_holds_a_last_sentence_with_no_line_end_for_clear() {
        // A datagram whose last sentence has no checksum and no line end
        // after it: the sentence is unfinished, and `clear` counts it.
        let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        parser.feed(b"$GPGGA,1\r\n$GPGLL,2");

        assert_eq!(parser.next_sentence().unwrap().unwrap().raw, b"$GPGGA,1");
        assert!(parser.next_sentence().is_none());
        assert_eq!(parser.clear(), b"$GPGLL,2".len());
    }

    #[test]
    fn streaming_counts_the_line_end_after_a_sentence_by_the_checksum_policy() {
        // With the checksum required, the line end that cut the sentence
        // short ends the attempt and is scanned on the next pull. With it
        // optional, the line end is the end of the sentence and goes
        // with it.
        let mut required = Streaming::new();
        required.feed(b"$GPGGA,1\r\n");
        assert!(matches!(
            required.next_sentence(),
            Some(Err(EnvelopeError::MissingChecksumDelimiter))
        ));
        assert_eq!(required.clear(), b"\r\n".len());

        let mut optional = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        optional.feed(b"$GPGGA,1\r\n");
        assert!(matches!(optional.next_sentence(), Some(Ok(_))));
        assert_eq!(optional.clear(), 0);
    }

    #[test]
    fn streaming_with_an_optional_checksum_reports_a_sentence_with_no_talker() {
        let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
        parser.feed(b"$\r\n$GPGGA,1\r\n");

        assert!(matches!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::TalkerTooShort))
        ));
        assert_eq!(parser.next_sentence().unwrap().unwrap().raw, b"$GPGGA,1");
    }

    // -----------------------------------------------------------------
    // Maximum line length
    // -----------------------------------------------------------------

    /// The next value below `bound` of a fixed pseudo-random sequence.
    fn next_below(state: &mut u32, bound: usize) -> usize {
        *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        usize::try_from(*state >> 16).unwrap() % bound
    }

    /// Every result a pull until `None` yields, as text, so that the
    /// results of two sources compare.
    fn pull_all(parser: &mut Streaming) -> Vec<String> {
        let mut results = Vec::new();
        while let Some(result) = parser.next_line() {
            results.push(alloc::format!("{result:?}"));
        }
        results
    }

    #[test]
    fn streaming_maximum_line_length_is_the_default_unless_set() {
        assert_eq!(DEFAULT_MAX_LINE_LEN, 4096);
        assert_eq!(Streaming::new().max_line_len(), DEFAULT_MAX_LINE_LEN);
        assert_eq!(Streaming::default().max_line_len(), DEFAULT_MAX_LINE_LEN);
        assert_eq!(Streaming::new().with_max_line_len(7).max_line_len(), 7);
    }

    #[test]
    fn streaming_yields_a_sentence_as_long_as_the_maximum_and_reports_a_longer_one() {
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let stream = concat(&[&sentence, b"\r\n"]);

        // The line end is not counted.
        let mut parser = Streaming::new().with_max_line_len(sentence.len());
        parser.feed(&stream);
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
        assert!(parser.next_sentence().is_none());

        let max_line_len = sentence.len() - 1;
        let mut parser = Streaming::new().with_max_line_len(max_line_len);
        parser.feed(&stream);
        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len }))
        );
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_default_maximum_takes_a_sentence_of_4096_bytes_and_no_longer() {
        // `$`, the body, `*` and two digits: four bytes beside the body.
        let fields = alloc::vec![b'1'; DEFAULT_MAX_LINE_LEN];
        let longest = build_sentence(&concat(&[b"GPGGA,", &fields[..DEFAULT_MAX_LINE_LEN - 10]]));
        assert_eq!(longest.len(), DEFAULT_MAX_LINE_LEN);
        let mut parser = Streaming::new();
        parser.feed(&longest);
        assert_eq!(parser.next_sentence().unwrap().unwrap().raw, longest);

        let too_long = build_sentence(&concat(&[b"GPGGA,", &fields[..DEFAULT_MAX_LINE_LEN - 9]]));
        let mut parser = Streaming::new();
        parser.feed(&too_long);
        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong {
                max_line_len: DEFAULT_MAX_LINE_LEN
            }))
        );
    }

    #[test]
    fn streaming_counts_a_line_from_the_first_backslash_of_its_tag_block_run() {
        let line = build_with_tag(b"s:r1", b"GPGGA,1,2,3");

        let mut parser = Streaming::new().with_max_line_len(line.len());
        parser.feed(&line);
        let sentence = parser.next_sentence().unwrap().unwrap();
        assert_eq!(contents(sentence.tag_blocks), [b"s:r1".as_slice()]);

        // The sentence alone is within this maximum. The line is not.
        let max_line_len = line.len() - 1;
        assert!(build_sentence(b"GPGGA,1,2,3").len() < max_line_len);
        let mut parser = Streaming::new().with_max_line_len(max_line_len);
        parser.feed(&line);
        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len }))
        );
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_yields_a_lone_run_as_long_as_the_maximum_and_reports_a_longer_one() {
        let run = closed_tag_block(b"s:r1");
        let stream = concat(&[&run, b"\r\n"]);

        let mut parser = Streaming::new().with_max_line_len(run.len());
        parser.feed(&stream);
        assert!(matches!(parser.next_line(), Some(Ok(Line::TagBlocks(_)))));
        assert!(parser.next_line().is_none());

        let max_line_len = run.len() - 1;
        let mut parser = Streaming::new().with_max_line_len(max_line_len);
        parser.feed(&stream);
        assert_eq!(
            parser.next_line().unwrap().unwrap_err(),
            EnvelopeError::LineTooLong { max_line_len }
        );
    }

    #[test]
    fn streaming_reports_an_unfinished_line_once_when_it_passes_the_maximum() {
        let mut parser = Streaming::new().with_max_line_len(16);
        parser.feed(b"$GPGGA,1,2,3,4,5");
        assert!(parser.next_sentence().is_none());

        // The seventeenth byte: the line cannot end within the maximum,
        // whatever follows.
        parser.feed(b",");
        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len: 16 }))
        );
        assert!(parser.next_sentence().is_none());

        // The rest of the line is skipped, with no second error.
        parser.feed(b"6,7,8*00\r\n");
        assert!(parser.next_sentence().is_none());
        assert_eq!(parser.clear(), 0);
    }

    #[test]
    fn streaming_yields_the_sentence_after_a_line_past_the_maximum() {
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let too_long = concat(&[b"$", &[b'x'; 40]]);

        for between in [b"".as_slice(), b"\r\n"] {
            let mut parser = Streaming::new().with_max_line_len(32);
            parser.feed(&concat(&[&too_long, between, &sentence]));

            assert_eq!(
                parser.next_sentence(),
                Some(Err(EnvelopeError::LineTooLong { max_line_len: 32 }))
            );
            assert_eq!(
                parser.next_sentence().unwrap().unwrap().sentence_type,
                "GGA",
                "with {between:?} between"
            );
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_reads_on_from_inside_a_tag_block_that_ran_past_the_maximum() {
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let stream = concat(&[b"\\s:", &[b'x'; 40], b"*00\\", &sentence]);
        let mut parser = Streaming::new().with_max_line_len(32);
        parser.feed(&stream);

        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len: 32 }))
        );
        // The backslash that closed the TAG block begins an attempt, as
        // in a stream that starts inside a TAG block.
        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::MalformedTagBlock))
        );
        let sentence = parser.next_sentence().unwrap().unwrap();
        assert_eq!(sentence.sentence_type, "GGA");
        assert!(sentence.tag_blocks.is_empty());
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_never_reports_bytes_that_begin_no_attempt() {
        let mut parser = Streaming::new().with_max_line_len(16);
        parser.feed(&[b'?'; 200]);

        assert!(parser.next_sentence().is_none());
        // The pull stepped past them all.
        assert_eq!(parser.clear(), 0);

        parser.feed(&[b'?'; 200]);
        parser.feed(&build_sentence(b"GPGGA,1,2,3"));
        assert_eq!(
            parser.next_sentence().unwrap().unwrap().sentence_type,
            "GGA"
        );
    }

    #[test]
    fn streaming_yields_every_sentence_of_a_feed_many_times_the_maximum() {
        let line = build_with_terminator(b"GPGGA,1,2,3", b"\r\n");
        let stream = line.repeat(500);
        let max_line_len = 2 * line.len();
        assert!(stream.len() > 100 * max_line_len);
        let mut parser = Streaming::new().with_max_line_len(max_line_len);

        parser.feed(&stream);

        let mut sentences = 0;
        while let Some(result) = parser.next_sentence() {
            assert!(result.is_ok());
            sentences += 1;
        }
        assert_eq!(sentences, 500);
    }

    #[test]
    fn streaming_keeps_every_byte_fed_before_the_first_pull() {
        let line = build_with_terminator(b"GPGGA,1,2,3", b"\r\n");
        let mut parser = Streaming::new().with_max_line_len(2 * line.len());

        for _ in 0..500 {
            parser.feed(&line);
        }

        let mut sentences = 0;
        while let Some(result) = parser.next_sentence() {
            assert!(result.is_ok());
            sentences += 1;
        }
        assert_eq!(sentences, 500);
    }

    #[test]
    fn streaming_with_a_maximum_of_usize_max_has_no_maximum() {
        let fields = alloc::vec![b'1'; 100_000];
        let sentence = build_sentence(&concat(&[b"GPGGA,", &fields]));
        let mut parser = Streaming::new().with_max_line_len(usize::MAX);

        parser.feed(&sentence);

        assert_eq!(parser.next_sentence().unwrap().unwrap().raw, sentence);
    }

    #[test]
    fn streaming_with_a_maximum_of_zero_reports_each_start_byte_and_scans_on() {
        let mut parser = Streaming::new().with_max_line_len(0);
        parser.feed(b"$GP!AI");

        for _ in 0..2 {
            assert_eq!(
                parser.next_sentence(),
                Some(Err(EnvelopeError::LineTooLong { max_line_len: 0 }))
            );
        }
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_resumes_at_the_first_byte_past_the_maximum() {
        // A TAG block of exactly the maximum, so the first byte past it
        // is the start byte of the sentence, which is within the maximum
        // on its own.
        let tag_block = closed_tag_block(b"s:receiver-1");
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let stream = concat(&[&tag_block, &sentence]);
        let max_line_len = tag_block.len();
        assert!(sentence.len() <= max_line_len);
        let mut parser = Streaming::new().with_max_line_len(max_line_len);
        parser.feed(&stream);

        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len }))
        );
        let sentence = parser.next_sentence().unwrap().unwrap();
        assert_eq!(sentence.sentence_type, "GGA");
        assert!(sentence.tag_blocks.is_empty());
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_reports_an_attempt_of_the_maximum_by_the_byte_that_ends_it() {
        // Sixteen bytes and then a byte that ends the attempt: it ended
        // within the maximum, so the fault is the missing `*`.
        for ending in [b"\r".as_slice(), b"$"] {
            let mut parser = Streaming::new().with_max_line_len(16);
            parser.feed(&concat(&[b"$GPGGA,1,2,3,4,5", ending]));
            assert_eq!(
                parser.next_sentence(),
                Some(Err(EnvelopeError::MissingChecksumDelimiter)),
                "ended by {ending:?}"
            );
        }

        // One byte more before the ending byte, and it did not.
        let mut parser = Streaming::new().with_max_line_len(16);
        parser.feed(b"$GPGGA,1,2,3,4,5,\r");
        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len: 16 }))
        );
    }

    #[test]
    fn streaming_consumes_the_whole_line_end_after_a_line_of_the_maximum() {
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let mut parser = Streaming::new().with_max_line_len(sentence.len());
        parser.feed(&concat(&[&sentence, b"\r\n"]));

        assert!(parser.next_sentence().unwrap().is_ok());

        // The LF stands past the bytes the scanner reads an attempt in.
        assert_eq!(parser.clear(), 0);
    }

    #[test]
    fn streaming_yields_the_same_however_a_stream_is_split_into_feeds() {
        const FRAMING_BYTES: &[u8] = b"$!\\*\r\n,Ag:1F0";
        // 15 and 24 bytes, so the maximums below fall on both sides of each.
        let sentence = build_sentence(b"GPGGA,1,2,3");
        let tagged = build_with_tag(b"s:r1", b"GPGGA,1,2,3");
        let mut state = 0x2545_F491_u32;
        let mut too_long = 0;
        let mut lines = 0;

        for _ in 0..4_000 {
            let max_line_len = [1, 4, 16, 23, 24, 40, 64][next_below(&mut state, 7)];
            let mut stream = Vec::new();
            for _ in 0..next_below(&mut state, 12) {
                match next_below(&mut state, 5) {
                    0 => stream.extend_from_slice(&sentence),
                    1 => stream.extend_from_slice(&tagged),
                    2 => stream.extend_from_slice(b"\r\n"),
                    _ => {
                        // Mostly bytes that end nothing, so attempts run long.
                        for _ in 0..next_below(&mut state, 40) {
                            let byte = if next_below(&mut state, 10) < 7 {
                                b'x'
                            } else {
                                FRAMING_BYTES[next_below(&mut state, FRAMING_BYTES.len())]
                            };
                            stream.push(byte);
                        }
                    }
                }
            }

            for policy in [ChecksumPolicy::Required, ChecksumPolicy::Optional] {
                let source = || {
                    Streaming::new()
                        .with_max_line_len(max_line_len)
                        .with_checksum_policy(policy)
                };
                let mut whole = source();
                whole.feed(&stream);
                let mut fed_whole = Vec::new();
                while let Some(result) = whole.next_line() {
                    match &result {
                        Ok(_) => lines += 1,
                        Err(EnvelopeError::LineTooLong { .. }) => too_long += 1,
                        Err(_) => {}
                    }
                    fed_whole.push(alloc::format!("{result:?}"));
                }

                let mut split = source();
                let mut fed_split = Vec::new();
                let mut rest = stream.as_slice();
                while !rest.is_empty() {
                    let feed_len = core::cmp::min(rest.len(), 1 + next_below(&mut state, 9));
                    let (feed, after) = rest.split_at(feed_len);
                    split.feed(feed);
                    // Not after every feed: a pull then sees several at once.
                    if next_below(&mut state, 4) != 0 {
                        fed_split.extend(pull_all(&mut split));
                    }
                    rest = after;
                }
                fed_split.extend(pull_all(&mut split));

                let shown = String::from_utf8_lossy(&stream);
                assert_eq!(
                    fed_split, fed_whole,
                    "maximum {max_line_len}, {policy:?}, stream {shown:?}"
                );
                assert_eq!(
                    split.clear(),
                    whole.clear(),
                    "unconsumed bytes: maximum {max_line_len}, {policy:?}, stream {shown:?}"
                );
            }
        }

        // The sweep says little unless both outcomes are common in it.
        assert!(too_long > 1_000, "{too_long} lines past the maximum");
        assert!(lines > 1_000, "{lines} lines");
    }

    // -----------------------------------------------------------------
    // Compaction
    // -----------------------------------------------------------------

    #[test]
    fn streaming_holds_about_one_feed_for_a_caller_that_pulls_after_each() {
        let line = build_with_terminator(b"GPGGA,1,2,3", b"\r\n");
        let stream = line.repeat(200);
        // Five bytes more than a line, so most feeds end inside a sentence
        // and leave an unfinished attempt behind.
        let feed_len = line.len() + 5;
        let mut parser = Streaming::new();
        let mut sentences = 0;

        for feed in stream.chunks(feed_len) {
            parser.feed(feed);
            while let Some(result) = parser.next_sentence() {
                assert!(result.is_ok());
                sentences += 1;
            }
            assert!(
                parser.buf.len() <= feed_len + 2 * line.len(),
                "the buffer holds {} bytes",
                parser.buf.len()
            );
        }

        assert_eq!(sentences, 200);
        assert_eq!(parser.buf.capacity(), INITIAL_CAPACITY);
    }

    #[test]
    fn streaming_feed_keeps_consumed_bytes_until_they_are_over_half_the_buffer() {
        let line = build_with_terminator(b"GPGGA,1,2,3", b"\r\n");
        let mut parser = Streaming::new();
        parser.feed(&line.repeat(4));
        assert!(parser.next_sentence().unwrap().is_ok());
        assert!(parser.next_sentence().unwrap().is_ok());

        // Half the buffer is consumed, which is not more than half.
        parser.feed(&line);
        assert_eq!(parser.buf.len(), 5 * line.len());

        // Three lines of five: the next feed releases them.
        assert!(parser.next_sentence().unwrap().is_ok());
        parser.feed(&line);
        assert_eq!(parser.buf.len(), 3 * line.len());
    }

    #[test]
    fn streaming_feed_releases_a_buffer_that_is_consumed_whole() {
        let mut parser = Streaming::new();
        parser.feed(&build_sentence(b"GPGGA,1,2,3"));
        assert!(parser.next_sentence().unwrap().is_ok());
        assert!(parser.next_sentence().is_none());

        parser.feed(b"$GP");

        assert_eq!(parser.buf, b"$GP");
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
    fn streaming_clear_keeps_the_maximum_line_length() {
        let mut parser = Streaming::new().with_max_line_len(16);
        parser.feed(b"$GP");
        parser.clear();

        parser.feed(b"$");
        parser.feed(&[b'?'; 64]);

        assert_eq!(
            parser.next_sentence(),
            Some(Err(EnvelopeError::LineTooLong { max_line_len: 16 }))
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
        assert_eq!(contents(s.tag_blocks), [b"c:1577836800".as_slice()]);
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
        assert_eq!(contents(s.tag_blocks), [b"c:1577836800".as_slice()]);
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
        assert_eq!(contents(first.tag_blocks), [b"c:1".as_slice()]);
        assert_eq!(first.sentence_type, "GGA");

        let second = parser.next_sentence().unwrap().unwrap();
        assert_eq!(contents(second.tag_blocks), [b"s:src2".as_slice()]);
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
            s.tag_blocks.last(),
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
        assert!(s.tag_blocks.is_empty());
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
        assert_eq!(contents(s.tag_blocks), [b"c:1234567890".as_slice()]);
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
                            s.tag_blocks.last().map(|t| t.content.to_vec()),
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
            assert!(s.tag_blocks.is_empty());
            assert_eq!(s.start_delimiter, delimiter);
            assert_eq!(s.sentence_type, "GGA");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_started_inside_the_first_tag_block_of_a_run_yields_one_error_then_the_rest() {
        let relayed = [b"s:relay".as_slice(), b"g:1-1-7"];
        // Past the opening backslash of the first TAG block, before its
        // closing one.
        let inside_first_tag_block = 9;

        for after_the_cut in [&relayed[..1], &relayed[..]] {
            let mut stream = closed_tag_block(b"c:1577836800");
            for content in after_the_cut {
                stream.extend(closed_tag_block(content));
            }
            stream.extend(build_with_terminator(b"INHDT,99.0,T", b"\r\n"));

            let mut parser = Streaming::new();
            parser.feed(&stream[inside_first_tag_block..]);

            // One error, for the cut TAG block alone.
            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MalformedTagBlock
            );
            let s = parser.next_sentence().unwrap().unwrap();
            assert_eq!(contents(s.tag_blocks), after_the_cut);
            assert_eq!(s.sentence_type, "HDT");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_started_inside_a_run_whose_next_tag_block_is_malformed_costs_the_sentence() {
        // As in a stream that is whole: a malformed TAG block directly
        // before a sentence costs that sentence.
        let stream = concat(&[
            &closed_tag_block(b"c:1577836800"),
            b"\\s:relay\\",
            &build_with_terminator(b"GPGGA,1", b"\r\n"),
            &build_sentence(b"INHDT,99.0,T"),
        ]);
        // Past the opening backslash of the first TAG block, before its
        // closing one.
        let inside_first_tag_block = 9;

        for start in [0, inside_first_tag_block] {
            let mut parser = Streaming::new();
            parser.feed(&stream[start..]);

            let mut yielded = Vec::new();
            while let Some(result) = parser.next_sentence() {
                if let Ok(s) = result {
                    yielded.push(s.sentence_type.to_owned());
                }
            }
            assert_eq!(yielded, ["HDT"], "stream from byte {start}");
        }
    }

    #[test]
    fn streaming_cut_anywhere_in_a_first_line_with_a_run_yields_at_most_one_error() {
        let first = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &build_with_tag_and_terminator(b"s:relay", b"AIVDM,1,1,,A,x,0", b"\r\n"),
        ]);
        let second = concat(&[
            &closed_tag_block(b"c:1577836801"),
            &build_with_tag_and_terminator(b"s:relay", b"GPGGA,1,2", b"\r\n"),
        ]);
        let stream = concat(&[&first, &second]);

        for cut in 0..first.len() {
            let mut parser = Streaming::new();
            parser.feed(&stream[cut..]);

            let mut errors = 0;
            let mut second_line = Vec::new();
            while let Some(result) = parser.next_sentence() {
                match result {
                    Err(_) => errors += 1,
                    Ok(s) if s.sentence_type == "GGA" => {
                        second_line.push(
                            s.tag_blocks
                                .iter()
                                .map(|t| t.content.to_vec())
                                .collect::<Vec<_>>(),
                        );
                    }
                    Ok(_) => {}
                }
            }
            assert!(errors <= 1, "{errors} errors, stream cut at byte {cut}");
            assert_eq!(
                second_line,
                [[b"c:1577836801".to_vec(), b"s:relay".to_vec()]],
                "stream cut at byte {cut}"
            );
        }
    }

    #[test]
    fn streaming_empty_pair_of_backslashes_before_junk_is_two_errors() {
        // The pair reads as the end of a cut TAG block and the start of
        // the next one, which the line end then cuts.
        let good = build_sentence(b"INHDT,99.0,T");
        let mut parser = Streaming::new();
        parser.feed(&concat(&[b"\\\\junk\r\n", &good]));

        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        let s = parser.next_sentence().unwrap().unwrap();
        assert!(s.tag_blocks.is_empty());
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
            assert_eq!(contents(s.tag_blocks), Vec::from_iter(tag_block));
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
            assert_eq!(contents(s.tag_blocks), [b"c:7".as_slice()]);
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
                assert_eq!(contents(s.tag_blocks), Vec::from_iter(*tag_block));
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
                assert_eq!(contents(s.tag_blocks), [b"c:7".as_slice()]);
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
        assert!(s.tag_blocks.is_empty());

        // Its sentence follows: the two are one tagged sentence.
        let mut parser = Streaming::new();
        parser.feed(&closed_tag_block(b"c:1"));
        assert!(parser.next_sentence().is_none());
        parser.feed(&sentence);
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(contents(s.tag_blocks), [b"c:1".as_slice()]);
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
                assert_eq!(contents(s.tag_blocks), [b"c:7".as_slice()]);
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    // -----------------------------------------------------------------
    // Several TAG blocks before a sentence or a line end are valid
    // -----------------------------------------------------------------

    #[test]
    fn streaming_carries_every_tag_block_of_a_run_in_the_order_sent() {
        // As a relay sends it: its own TAG block after the ones that were
        // there, directly before the sentence.
        let relayed = build_with_tag(b"s:relay", b"INHDT,99.0,T");
        let two = concat(&[&closed_tag_block(b"c:1577836800"), &relayed]);
        let three = concat(&[&closed_tag_block(b"g:1-1-7"), &two]);
        // Its checksum is advisory (ADR-0006), so it is a TAG block still.
        let bad_checksum = concat(&[
            &closed_tag_block_with_bad_checksum(b"c:1577836800"),
            &relayed,
        ]);

        for (line, contents, checksums) in [
            (
                two,
                [b"c:1577836800".as_slice(), b"s:relay"].as_slice(),
                [true, true].as_slice(),
            ),
            (
                three,
                &[b"g:1-1-7".as_slice(), b"c:1577836800", b"s:relay"],
                &[true, true, true],
            ),
            (
                bad_checksum,
                &[b"c:1577836800".as_slice(), b"s:relay"],
                &[false, true],
            ),
        ] {
            let mut parser = Streaming::new();
            parser.feed(&line);

            let s = parser.next_sentence().unwrap().unwrap();
            let found: Vec<&[u8]> = s.tag_blocks.iter().map(|t| t.content).collect();
            assert_eq!(found, contents);
            let judged: Vec<bool> = s.tag_blocks.iter().map(|t| t.checksum_ok).collect();
            assert_eq!(judged, checksums);
            assert_eq!(s.sentence_type, "HDT");
            assert!(parser.next_sentence().is_none());
        }
    }

    #[test]
    fn streaming_run_fed_a_byte_at_a_time_is_one_run() {
        let line = concat(&[
            &closed_tag_block(b"g:1-1-7"),
            &closed_tag_block(b"c:1577836800"),
            &build_with_tag(b"s:relay", b"INHDT,99.0,T"),
        ]);
        let (last, rest) = line.split_last().unwrap();

        let mut parser = Streaming::new();
        for byte in rest {
            parser.feed(&[*byte]);
            assert!(parser.next_sentence().is_none());
        }
        parser.feed(&[*last]);

        let s = parser.next_sentence().unwrap().unwrap();
        let found: Vec<&[u8]> = s.tag_blocks.iter().map(|t| t.content).collect();
        assert_eq!(found, [b"g:1-1-7".as_slice(), b"c:1577836800", b"s:relay"]);
    }

    #[test]
    fn streaming_fault_inside_a_run_is_an_error_and_the_sentence_carries_the_rest() {
        let tail = concat(&[
            &closed_tag_block(b"c:7"),
            &build_with_tag(b"s:relay", b"INHDT,99.0,T"),
        ]);
        for malformed in MALFORMED_TAG_BLOCKS {
            // The fault opens the run, or stands after a well-formed TAG
            // block: the TAG blocks before it go with it.
            let first = concat(&[malformed, &tail]);
            let second = concat(&[&closed_tag_block(b"g:1-1-7"), malformed, &tail]);
            for stream in [first, second] {
                let mut parser = Streaming::new();
                parser.feed(&stream);

                assert_eq!(
                    parser.next_sentence().unwrap().unwrap_err(),
                    EnvelopeError::MalformedTagBlock
                );
                let s = parser.next_sentence().unwrap().unwrap();
                let found: Vec<&[u8]> = s.tag_blocks.iter().map(|t| t.content).collect();
                assert_eq!(found, [b"c:7".as_slice(), b"s:relay"]);
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    #[test]
    fn streaming_backslash_too_many_inside_a_run_is_an_error_and_the_sentence_carries_the_rest() {
        let stream = concat(&[
            &closed_tag_block(b"g:1-1-7"),
            b"\\",
            &closed_tag_block(b"c:7"),
            &build_with_tag(b"s:relay", b"INHDT,99.0,T"),
        ]);
        let mut parser = Streaming::new();
        parser.feed(&stream);

        assert_eq!(
            parser.next_sentence().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(contents(s.tag_blocks), [b"c:7".as_slice(), b"s:relay"]);
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_fault_in_the_last_tag_block_of_a_run_costs_the_sentence() {
        let sentence = build_sentence(b"INHDT,99.0,T");
        for malformed in MALFORMED_TAG_BLOCKS {
            let stream = concat(&[&closed_tag_block(b"c:7"), malformed, &sentence]);
            let mut parser = Streaming::new();
            parser.feed(&stream);

            assert_eq!(
                parser.next_sentence().unwrap().unwrap_err(),
                EnvelopeError::MalformedTagBlock
            );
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
                assert_eq!(contents(s.tag_blocks), [b"c:7".as_slice()]);
                assert!(parser.next_sentence().is_none());
            }
        }
    }

    #[test]
    fn streaming_reads_a_run_that_does_not_start_at_the_cursor() {
        // Junk does not move the cursor, so the run of the sentence then
        // starts further on in the buffer; after a lone run and its line
        // end it starts at the cursor.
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
            assert_eq!(
                contents(s.tag_blocks),
                [b"c:1577836800".as_slice(), b"s:relay"]
            );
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
            assert_eq!(contents(s.tag_blocks), [b"c:7".as_slice()]);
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
        assert!(s.tag_blocks.is_empty());
        assert!(parser.next_sentence().is_none());
    }

    #[test]
    fn streaming_tag_block_fed_alone_joins_the_tag_block_and_sentence_fed_next() {
        let mut parser = Streaming::new();
        parser.feed(&closed_tag_block(b"c:1577836800"));
        assert!(parser.next_sentence().is_none());

        parser.feed(&build_with_tag(b"s:relay", b"INHDT,99.0,T"));
        let s = parser.next_sentence().unwrap().unwrap();
        assert_eq!(
            contents(s.tag_blocks),
            [b"c:1577836800".as_slice(), b"s:relay"]
        );
        assert!(parser.next_sentence().is_none());
    }

    // -----------------------------------------------------------------
    // Lines: a lone TAG block run is yielded by next_line
    // -----------------------------------------------------------------

    /// The contents of the TAG blocks of a lone run, or a panic for any
    /// other answer.
    fn lone_run_contents(answer: Option<Result<Line<'_>, EnvelopeError>>) -> Vec<Vec<u8>> {
        match answer {
            Some(Ok(Line::TagBlocks(run))) => run.iter().map(|t| t.content.to_vec()).collect(),
            other => panic!("expected a lone TAG block run, got {other:?}"),
        }
    }

    #[test]
    fn streaming_next_line_yields_a_lone_run_once_a_line_end_follows() {
        let tagged = build_with_tag(b"c:7", b"INHDT,99.0,T");
        let good = closed_tag_block(b"c:1");
        // Its checksum is advisory (ADR-0006), so it is a TAG block still.
        let bad_checksum = closed_tag_block_with_bad_checksum(b"c:1");

        for (tag_block, checksums_ok) in [(good.as_slice(), true), (&bad_checksum, false)] {
            for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
                let mut parser = Streaming::new();
                parser.feed(&concat(&[tag_block, line_end, &tagged]));

                let Line::TagBlocks(run) = parser.next_line().unwrap().unwrap() else {
                    panic!("a TAG block before a line end was not yielded as a lone run");
                };
                assert_eq!(run.as_bytes(), tag_block);
                assert_eq!(run.checksums_ok(), checksums_ok);

                // The sentence has its own run: the line end broke the
                // link to the lone one.
                let Line::Sentence(s) = parser.next_line().unwrap().unwrap() else {
                    panic!("the sentence was not yielded as a sentence");
                };
                let found: Vec<&[u8]> = s.tag_blocks.iter().map(|t| t.content).collect();
                assert_eq!(found, [b"c:7".as_slice()]);
                assert!(parser.next_line().is_none());
            }
        }
    }

    #[test]
    fn streaming_next_line_yields_several_tag_blocks_before_a_line_end_as_one_lone_run() {
        let two = concat(&[&closed_tag_block(b"g:1-2-7"), &closed_tag_block(b"c:1")]);
        let three = concat(&[&closed_tag_block(b"n:4"), &two]);

        for (tag_blocks, contents) in [
            (
                two.as_slice(),
                [b"g:1-2-7".to_vec(), b"c:1".to_vec()].as_slice(),
            ),
            (
                &three,
                &[b"n:4".to_vec(), b"g:1-2-7".to_vec(), b"c:1".to_vec()],
            ),
        ] {
            for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
                let mut parser = Streaming::new();
                parser.feed(&concat(&[tag_blocks, line_end]));

                assert_eq!(lone_run_contents(parser.next_line()), contents);
                assert!(parser.next_line().is_none());
            }
        }
    }

    #[test]
    fn streaming_fault_before_a_line_end_run_is_an_error_then_the_rest_as_a_lone_run() {
        for malformed in MALFORMED_TAG_BLOCKS {
            let stream = concat(&[
                &closed_tag_block(b"g:1-2-7"),
                malformed,
                &closed_tag_block(b"c:1"),
                b"\r\n",
            ]);
            let mut parser = Streaming::new();
            parser.feed(&stream);

            assert_eq!(
                parser.next_line().unwrap().unwrap_err(),
                EnvelopeError::MalformedTagBlock
            );
            assert_eq!(lone_run_contents(parser.next_line()), [b"c:1".to_vec()]);
            assert!(parser.next_line().is_none());
        }
    }

    #[test]
    fn streaming_started_inside_a_lone_run_yields_one_error_then_the_rest_as_a_lone_run() {
        let stream = concat(&[
            &closed_tag_block(b"c:1577836800"),
            &closed_tag_block(b"s:relay"),
            b"\r\n",
        ]);
        // Past the opening backslash of the first TAG block, before its
        // closing one.
        let inside_first_tag_block = 9;

        let mut parser = Streaming::new();
        parser.feed(&stream[inside_first_tag_block..]);

        assert_eq!(
            parser.next_line().unwrap().unwrap_err(),
            EnvelopeError::MalformedTagBlock
        );
        assert_eq!(lone_run_contents(parser.next_line()), [b"s:relay".to_vec()]);
        assert!(parser.next_line().is_none());
    }

    #[test]
    fn streaming_next_line_waits_for_what_follows_a_run_at_the_end_of_the_buffer() {
        let run = concat(&[&closed_tag_block(b"g:1-2-7"), &closed_tag_block(b"c:1")]);

        // A line end follows: the run is lone.
        let mut parser = Streaming::new();
        parser.feed(&run);
        assert!(parser.next_line().is_none());
        parser.feed(b"\r\n");
        assert_eq!(
            lone_run_contents(parser.next_line()),
            [b"g:1-2-7".to_vec(), b"c:1".to_vec()]
        );

        // A sentence follows: the run is the sentence's.
        let mut parser = Streaming::new();
        parser.feed(&run);
        assert!(parser.next_line().is_none());
        parser.feed(&build_sentence(b"INHDT,99.0,T"));
        let Line::Sentence(s) = parser.next_line().unwrap().unwrap() else {
            panic!("the sentence was not yielded as a sentence");
        };
        assert_eq!(s.tag_blocks.as_bytes(), run);
    }

    #[test]
    fn streaming_next_line_yields_lines_and_errors_in_the_order_sent() {
        // A group as NMEA 0183 allows it, its first line a lone run; then
        // a fault, and an untagged sentence.
        let stream = concat(&[
            &closed_tag_block(b"g:1-3-7,s:r1,c:1577836800"),
            b"\r\n",
            &build_with_tag_and_terminator(b"g:2-3-7", b"AIVDM,2,1,3,A,x,0", b"\r\n"),
            &build_with_tag_and_terminator(b"g:3-3-7", b"AIVDM,2,2,3,A,y,2", b"\r\n"),
            b"$GPGGA,1,2\r\n",
            &build_with_terminator(b"INHDT,99.0,T", b"\r\n"),
        ]);
        let mut parser = Streaming::new();
        parser.feed(&stream);

        let mut seen = Vec::new();
        while let Some(answer) = parser.next_line() {
            seen.push(match answer {
                Ok(Line::TagBlocks(run)) => alloc::format!("run {:?}", run.source()),
                Ok(Line::Sentence(s)) => {
                    alloc::format!("{} {}", s.sentence_type, s.tag_blocks.len())
                }
                Err(error) => alloc::format!("{error:?}"),
            });
        }

        assert_eq!(
            seen,
            [
                "run Some([114, 49])",
                "VDM 1",
                "VDM 1",
                "MissingChecksumDelimiter",
                "HDT 0",
            ]
        );
    }

    #[test]
    fn streaming_next_sentence_is_next_line_without_the_lone_runs() {
        let stream = concat(&[
            &closed_tag_block(b"g:1-2-7,s:r1"),
            b"\r\n",
            &build_with_tag_and_terminator(b"g:2-2-7", b"AIVDM,1,1,,A,x,0", b"\r\n"),
            &closed_tag_block(b"c:1"),
            &closed_tag_block(b"c:2"),
            b"\n",
            b"$GPGGA,1,2\r\n",
            MALFORMED_TAG_BLOCKS[0],
            b"\r\n",
            &build_with_terminator(b"INHDT,99.0,T", b"\r\n"),
        ]);

        let mut by_line = Streaming::new();
        by_line.feed(&stream);
        let mut lone_runs = 0;
        let mut from_lines = Vec::new();
        while let Some(answer) = by_line.next_line() {
            match answer {
                Ok(Line::TagBlocks(_)) => lone_runs += 1,
                Ok(Line::Sentence(s)) => from_lines.push(alloc::format!("{:?}", Ok::<_, ()>(s))),
                Err(error) => from_lines.push(alloc::format!("{:?}", Err::<(), _>(error))),
            }
        }

        let mut by_sentence = Streaming::new();
        by_sentence.feed(&stream);
        let mut from_sentences = Vec::new();
        while let Some(answer) = by_sentence.next_sentence() {
            from_sentences.push(alloc::format!("{answer:?}"));
        }

        assert_eq!(lone_runs, 2);
        assert_eq!(from_sentences.len(), 4);
        assert_eq!(from_lines, from_sentences);
    }

    #[test]
    fn streaming_clear_counts_the_whole_of_a_run_that_nothing_follows() {
        let run = concat(&[&closed_tag_block(b"c:1"), &closed_tag_block(b"c:2")]);
        let unclosed = concat(&[&run, &unclosed_tag_block(b"c:3")]);

        for waiting in [run, unclosed] {
            let mut parser = Streaming::new();
            parser.feed(&waiting);

            // The run waits for what follows it, by either pull.
            assert!(parser.next_sentence().is_none());
            assert!(parser.next_line().is_none());

            assert_eq!(parser.clear(), waiting.len());
        }
    }

    #[test]
    fn streaming_lone_run_is_consumed_with_its_line_end() {
        for line_end in [b"\r".as_slice(), b"\n", b"\r\n"] {
            let mut parser = Streaming::new();
            parser.feed(&concat(&[&closed_tag_block(b"c:1"), line_end]));

            assert!(matches!(parser.next_line(), Some(Ok(Line::TagBlocks(_)))));

            // Nothing is left unconsumed, as after a sentence and its
            // line end.
            assert_eq!(parser.clear(), 0, "line end {line_end:?}");
        }
    }

    #[test]
    fn streaming_next_line_reports_a_line_past_the_maximum_as_next_sentence_does() {
        let mut parser = Streaming::new().with_max_line_len(16);
        parser.feed(b"$");
        parser.feed(&[b'?'; 64]);

        assert_eq!(
            parser.next_line().unwrap().unwrap_err(),
            EnvelopeError::LineTooLong { max_line_len: 16 }
        );
    }
}
