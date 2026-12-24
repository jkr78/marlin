//! The AIS typed parser — `feed` / `next_message` over any
//! [`SentenceSource`].
//!
//! This is the AIS-layer analogue of `marlin_nmea_0183::Nmea0183Parser`.
//! It composes four pieces this crate already exposes:
//!
//! 1. An envelope-level [`SentenceSource`] that yields [`RawSentence`]
//!    values: `OneShot`, `Streaming`, or the envelope's `Parser` enum
//!    for a source mode chosen at runtime.
//! 2. [`parse_aivdm_wrapper`](crate::parse_aivdm_wrapper) to pull the
//!    AIVDM/AIVDO header out of each `RawSentence`.
//! 3. [`AisReassembler`] to reassemble multi-fragment messages.
//! 4. [`decode_message_with`](crate::decode_message_with) to turn the
//!    armored payload into a typed [`AisMessage`] under the parser's
//!    [`AisDecodeOptions`].
//!
//! The downstream caller sees the same shape as every other parser in
//! the workspace:
//!
//! ```text
//! parser.feed(&bytes);
//! while let Some(result) = parser.next_message() {
//!     match result { ... }
//! }
//! ```
//!
//! A second pull, `next_tagged_message`, takes the place of
//! `next_message` in that loop for a caller that wants the TAG blocks
//! of each message: it yields a [`TaggedAisMessage`]. It reads lines
//! from a [`LineSource`], which the envelope's sources are, and
//! assembles the TAG block groups among them with a fifth piece, the
//! envelope's [`TagBlockGroupAssembler`], so that a message comes with
//! the TAG blocks of its whole group.

use alloc::{boxed::Box, collections::VecDeque, vec::Vec};

use marlin_nmea_envelope::{
    Grouped, Line, LineSource, RawSentence, SentenceSource, TagBlockGroup, TagBlockGroupAssembler,
    TagBlocks,
};

use crate::{
    armor, decode_message_with, parse_aivdm_wrapper, reassembly::read_held_runs, AisDecodeOptions,
    AisError, AisMessage, AisReassembler, AivdmHeader, ReassembledPayload,
};

// ---------------------------------------------------------------------------
// Typed parser
// ---------------------------------------------------------------------------

/// Typed AIS parser wrapping any envelope-level [`SentenceSource`].
///
/// To choose the source mode at runtime, wrap
/// [`marlin_nmea_envelope::Parser`] (re-exported as [`crate::Parser`]):
/// it is a [`SentenceSource`] like [`crate::OneShot`] and
/// [`crate::Streaming`], and the whole API of this type is available
/// on it.
///
/// Carries its own [`AisReassembler`] so multi-sentence messages are
/// reassembled transparently. Each [`next_message`](Self::next_message)
/// call either yields a complete [`AisMessage`], an error, or `None`
/// (no complete message available yet).
///
/// [`next_tagged_message`](Self::next_tagged_message) is the pull for a
/// caller that wants the TAG blocks of each message, its `s:` or its
/// `c:`: it yields the message as a [`TaggedAisMessage`], and carries a
/// [`TagBlockGroupAssembler`] for the TAG block groups of the feed. A
/// parser is driven by one of the two pulls.
///
/// One parser takes the lines of one receiver, and on the tagged pull
/// those of one sender, for the reason [`AisReassembler`] and
/// [`TagBlockGroupAssembler`] each give: a receiver counts its own
/// sequential ids, and a sender its own group codes.
///
/// Every constructor starts with the default [`AisDecodeOptions`], on
/// both pulls; [`with_options`](Self::with_options) and
/// [`set_options`](Self::set_options) choose others.
#[derive(Debug)]
pub struct AisFragmentParser<P> {
    inner: P,
    reassembler: AisReassembler,
    /// Links the lines of each TAG block group for
    /// [`next_tagged_message`](AisFragmentParser::next_tagged_message).
    /// [`next_message`](AisFragmentParser::next_message) never feeds
    /// it.
    group_assembler: TagBlockGroupAssembler,
    /// What the last complete TAG block group gave, oldest first,
    /// waiting for
    /// [`next_tagged_message`](AisFragmentParser::next_tagged_message).
    ready: VecDeque<Result<TaggedAisMessage, AisError>>,
    options: AisDecodeOptions,
}

impl<P> AisFragmentParser<P> {
    /// Wrap `inner` with a default-sized reassembler
    /// ([`crate::DEFAULT_MAX_PARTIALS`] slots) and a default TAG block
    /// group assembler.
    #[must_use]
    pub fn new(inner: P) -> Self {
        Self::with_reassembler(inner, AisReassembler::new())
    }

    /// Wrap `inner` with a caller-supplied reassembler. Use this to
    /// pick a non-default `max_partials`. The TAG block group assembler
    /// is a default one.
    #[must_use]
    pub fn with_reassembler(inner: P, reassembler: AisReassembler) -> Self {
        Self::with_group_assembler(inner, reassembler, TagBlockGroupAssembler::new())
    }

    /// Wrap `inner` with a default-sized reassembler and caller-provided
    /// [`AisDecodeOptions`]. To choose both the reassembler and the
    /// options, call [`set_options`](Self::set_options) on a parser from
    /// [`with_reassembler`](Self::with_reassembler).
    ///
    /// ```
    /// use marlin_ais::{
    ///     AisCorrection, AisDecodeOptions, AisFragmentParser, OneShot, ShortPayload,
    /// };
    ///
    /// // A Type 18 one armor character (6 bits) short of its floor.
    /// let options = AisDecodeOptions::default()
    ///     .with_short_payload(ShortPayload::Pad { max_bits: 6 });
    /// let mut parser = AisFragmentParser::with_options(OneShot::new(), options);
    /// parser.feed(b"!AIVDM,1,1,,A,B3u?640000CVgO8l;8Md6GqUoP0,0*06");
    /// let msg = parser.next_message().unwrap().unwrap();
    /// assert_eq!(
    ///     msg.corrections,
    ///     [AisCorrection::PaddedShort { floor_bits: 168, total_bits: 162 }],
    /// );
    /// ```
    #[must_use]
    pub fn with_options(inner: P, options: AisDecodeOptions) -> Self {
        let mut parser = Self::new(inner);
        parser.options = options;
        parser
    }

    /// Borrow the current [`AisDecodeOptions`].
    #[must_use]
    pub fn options(&self) -> &AisDecodeOptions {
        &self.options
    }

    /// Replace the [`AisDecodeOptions`]. Every message that completes
    /// after this call decodes under the new options.
    pub fn set_options(&mut self, options: AisDecodeOptions) {
        self.options = options;
    }

    /// Wrap `inner` with a caller-supplied reassembler and a
    /// caller-supplied TAG block group assembler. Use this to pick the
    /// limits or the age limit of the groups that
    /// [`next_tagged_message`](Self::next_tagged_message) assembles; a
    /// default one holds
    /// [`DEFAULT_MAX_OPEN_GROUPS`](marlin_nmea_envelope::DEFAULT_MAX_OPEN_GROUPS)
    /// open groups of up to
    /// [`DEFAULT_MAX_GROUP_LINES`](marlin_nmea_envelope::DEFAULT_MAX_GROUP_LINES)
    /// lines, with no age limit.
    #[must_use]
    pub fn with_group_assembler(
        inner: P,
        reassembler: AisReassembler,
        group_assembler: TagBlockGroupAssembler,
    ) -> Self {
        Self {
            inner,
            reassembler,
            group_assembler,
            options: AisDecodeOptions::default(),
            ready: VecDeque::new(),
        }
    }

    /// Borrow the source this parser wraps.
    #[must_use]
    pub fn inner(&self) -> &P {
        &self.inner
    }

    /// Mutably borrow the source this parser wraps.
    pub fn inner_mut(&mut self) -> &mut P {
        &mut self.inner
    }

    /// Borrow the reassembler — useful for diagnostics
    /// ([`AisReassembler::held_partials`](crate::AisReassembler::held_partials)).
    #[must_use]
    pub fn reassembler(&self) -> &AisReassembler {
        &self.reassembler
    }

    /// Borrow the TAG block group assembler — useful for diagnostics
    /// ([`TagBlockGroupAssembler::open_groups`],
    /// [`TagBlockGroupAssembler::held_lines`]).
    #[must_use]
    pub fn group_assembler(&self) -> &TagBlockGroupAssembler {
        &self.group_assembler
    }

    /// Advance the reassembler's clock to `now_ms`, discarding partials
    /// past the age limit. Each timeout surfaces as
    /// `Err(AisError::ReassemblyDiscarded(_))` from the following calls
    /// of [`next_message`](Self::next_message) or
    /// [`next_tagged_message`](Self::next_tagged_message), and fragments
    /// pulled after this call are stamped with `now_ms`.
    ///
    /// The clock of the TAG block group assembler advances with it. An
    /// open group past that assembler's age limit is discarded, and
    /// surfaces as `Err(AisError::GroupDiscarded(_))` from the following
    /// calls of [`next_tagged_message`](Self::next_tagged_message).
    ///
    /// Only meaningful with an
    /// [`AisReassembler::with_timeout_ms`](crate::AisReassembler::with_timeout_ms)
    /// reassembler or a
    /// [`TagBlockGroupAssembler::with_timeout_ms`] assembler. `now_ms` is
    /// a monotonic millisecond timestamp chosen by the caller (e.g.
    /// `Instant::now().duration_since(epoch).as_millis()`
    /// in std, or a platform tick counter in embedded); the crate never
    /// reads a clock itself (ADR-0004).
    pub fn tick(&mut self, now_ms: u64) {
        self.reassembler.tick(now_ms);
        self.group_assembler.tick(now_ms);
    }

    /// Unwrap back to the source this parser wraps. The reassembler
    /// and the TAG block group assembler are dropped with any partials
    /// and open groups they hold, with no discard record, and so is
    /// what a complete group had still to give to
    /// [`next_tagged_message`](Self::next_tagged_message).
    #[must_use]
    pub fn into_inner(self) -> P {
        self.inner
    }
}

impl<P: SentenceSource> AisFragmentParser<P> {
    /// Push raw bytes into the source this parser wraps.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.inner.feed(bytes);
    }
}

impl<P> AisFragmentParser<P>
where
    P: for<'a> SentenceSource<Item<'a> = RawSentence<'a>>,
{
    /// Pull the next complete AIS message.
    ///
    /// Returns:
    ///
    /// - `Some(Ok(message))` — envelope parsed, fragments reassembled,
    ///   typed decode succeeded.
    /// - `Some(Err(AisError::Envelope(_)))` — envelope-level failure
    ///   (checksum, framing). The source has advanced past the bad
    ///   bytes.
    /// - `Some(Err(AisError::NotAnAisSentence))` — the source yielded a
    ///   non-AIS sentence (e.g. `$GPGGA`). Callers that mix AIS and NMEA
    ///   on the same channel should run a
    ///   `marlin_nmea_0183::Nmea0183Parser` alongside this one, or strip
    ///   non-AIS traffic before feeding here.
    /// - `Some(Err(AisError::ReassemblyOutOfOrder))` — the fragment
    ///   just pulled was out of order.
    /// - `Some(Err(AisError::ReassemblyDiscarded(_)))` — the
    ///   reassembler discarded a partial, by replacement, timeout,
    ///   eviction or a fragment out of order. One per discarded
    ///   partial, so an out-of-order fragment on an open partial gives
    ///   two results: its own error, then the partial's record. See
    ///   [`AisReassembler`](crate::AisReassembler).
    /// - `Some(Err(..))` — other decoding failures (armor, bit reader,
    ///   a payload length the parser's [`AisDecodeOptions`] reject).
    /// - `None` — nothing to yield until more bytes are fed or a
    ///   [`tick`](Self::tick) times a partial out; call
    ///   [`feed`](Self::feed).
    ///
    /// The message comes with no TAG block, and a `g:` field changes
    /// nothing here: a line of a TAG block group is decoded as any other
    /// sentence. [`next_tagged_message`](Self::next_tagged_message)
    /// yields the message with the TAG blocks of its lines and of its
    /// group. Drive a parser with one of the two pulls: mixing them on
    /// one parser is not supported, for the reason given there.
    pub fn next_message(&mut self) -> Option<Result<AisMessage, AisError>> {
        loop {
            // Discard records queued by the previous feed or by `tick`
            // surface before the next sentence is pulled, so they are
            // never reordered past the fragment that follows them.
            if let Some(err) = self.reassembler.take_pending_error() {
                return Some(Err(err));
            }
            let raw = match self.inner.next_sentence() {
                Some(Ok(r)) => r,
                Some(Err(e)) => return Some(Err(AisError::from(e))),
                None => return None,
            };
            match feed_sentence(&mut self.reassembler, &raw) {
                Ok(Some(assembled)) => return Some(finish_assembled(&assembled, &self.options)),
                Ok(None) => {}
                Err(e) => return Some(Err(e)),
            }
        }
    }
}

impl<P: LineSource> AisFragmentParser<P> {
    /// Pull the next complete AIS message as a tagged message: with the
    /// TAG blocks of the lines that carried it, which
    /// [`TaggedAisMessage::tag_blocks`] reads.
    ///
    /// This pull reads lines, where
    /// [`next_message`](Self::next_message) reads sentences, and feeds
    /// each to the parser's [`TagBlockGroupAssembler`]:
    ///
    /// - A line with no `g:` field is taken at once. Its sentence is a
    ///   fragment, as for `next_message`. A lone TAG block run yields
    ///   nothing, and its TAG blocks join no message.
    /// - A line of a TAG block group is held until the last line of its
    ///   group arrives. The sentences of the group are then taken in
    ///   the order sent, each fragment bringing the TAG blocks of the
    ///   whole group. A sentence of the group that is not AIS yields
    ///   its [`AisError::NotAnAisSentence`] then.
    /// - A line that its group cannot use is not decoded. NMEA 0183
    ///   4.10 (7.7) rules that no line of a group is used unless the
    ///   whole group is, and this pull follows it, with no switch: a
    ///   caller that would sooner have every message than the TAG
    ///   blocks of its group drives the parser with `next_message`.
    ///
    /// So a message of a group comes after a message that arrived
    /// between the lines of that group, and a feed with no `g:` field
    /// yields the messages and the errors of `next_message`, in its
    /// order.
    ///
    /// Returns what [`next_message`](Self::next_message) returns, with a
    /// [`TaggedAisMessage`] in place of the message, and two errors
    /// more:
    ///
    /// - `Some(Err(AisError::Group(_)))` — the line just pulled cannot
    ///   join the group its `g:` field claims: the field does not read,
    ///   the line is out of order, or the group is above the line limit
    ///   of the assembler.
    /// - `Some(Err(AisError::GroupDiscarded(_)))` — the assembler
    ///   discarded an open group, by replacement, timeout, eviction or
    ///   a line out of order. The record holds the lines the group had.
    ///   One per discarded group, so a line out of order on an open
    ///   group gives two results: its own error, then the group's
    ///   record. See [`TagBlockGroupAssembler`].
    ///
    /// What a line gives comes first: its own error, or the results of
    /// the group it completed. Queued discard records follow, before
    /// the next line is pulled: the reassembler's, then the
    /// assembler's. So a group of one line that replaces an open group
    /// yields its messages, then the record of the group it replaced.
    ///
    /// Drive a parser with one of the two pulls. Mixing them on one
    /// parser is not supported: `next_message` sees neither the lines
    /// this pull holds in an open group nor what a complete group has
    /// still to give.
    ///
    /// ```
    /// use marlin_ais::{AisFragmentParser, AisMessageBody, Streaming};
    ///
    /// // `s:` and `c:` stand on the first line of the group alone.
    /// let mut parser = AisFragmentParser::new(Streaming::new());
    /// parser.feed(b"\\g:1-2-7,s:r1,c:1577836800*3B\\!AIVDM,2,1,3,A,55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,0*3D\r\n");
    /// assert!(parser.next_tagged_message().is_none());
    /// parser.feed(b"\\g:2-2-7*6A\\!AIVDM,2,2,3,A,1@0000000000000,2*56\r\n");
    ///
    /// let tagged = parser.next_tagged_message().unwrap().unwrap();
    /// assert!(matches!(tagged.message.body, AisMessageBody::Type5(_)));
    /// assert_eq!(tagged.tag_blocks().source(), Some(b"r1".as_slice()));
    /// assert_eq!(tagged.tag_blocks().unix_time(), Some(1_577_836_800));
    /// ```
    pub fn next_tagged_message(&mut self) -> Option<Result<TaggedAisMessage, AisError>> {
        loop {
            // What the last complete group gave comes first: its lines
            // arrived before anything still to be pulled, and before
            // any record its last line or a later `tick` queued.
            if let Some(result) = self.ready.pop_front() {
                return Some(result);
            }
            // Then the queued discard records: the reassembler's as in
            // `next_message`, and after them the assembler's.
            if let Some(err) = self.reassembler.take_pending_error() {
                return Some(Err(err));
            }
            if let Some(discarded) = self.group_assembler.take_discard() {
                return Some(Err(AisError::GroupDiscarded(Box::new(discarded))));
            }
            let line = match self.inner.next_line()? {
                Ok(line) => line,
                Err(e) => return Some(Err(AisError::from(e))),
            };
            match self.group_assembler.feed(&line) {
                Ok(Grouped::NotGrouped) => {
                    // A lone TAG block run holds no sentence to decode.
                    let Line::Sentence(raw) = line else {
                        continue;
                    };
                    match feed_sentence(&mut self.reassembler, &raw) {
                        Ok(Some(assembled)) => {
                            return Some(finish_tagged(assembled, &self.options))
                        }
                        Ok(None) => {}
                        Err(e) => return Some(Err(e)),
                    }
                }
                Ok(Grouped::Held) => {}
                Ok(Grouped::Complete(group)) => {
                    take_group(
                        &group,
                        &mut self.reassembler,
                        &mut self.ready,
                        &self.options,
                    );
                }
                Err(e) => return Some(Err(AisError::Group(e))),
            }
        }
    }
}

impl<P: Default> Default for AisFragmentParser<P> {
    fn default() -> Self {
        Self::new(P::default())
    }
}

/// A tagged message: a decoded AIS message together with the TAG blocks
/// of the lines that carried it.
/// [`AisFragmentParser::next_tagged_message`] yields it.
///
/// ```
/// use marlin_ais::{AisFragmentParser, AisMessageBody, OneShot, TaggedAisMessage};
///
/// let mut parser = AisFragmentParser::new(OneShot::new());
/// parser.feed(b"\\s:r003669959,c:1577836800*70\\!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23");
///
/// let tagged: TaggedAisMessage = parser.next_tagged_message().unwrap().unwrap();
/// assert!(matches!(tagged.message.body, AisMessageBody::Type1(_)));
/// assert_eq!(tagged.tag_blocks().source(), Some(b"r003669959".as_slice()));
/// assert_eq!(tagged.tag_blocks().unix_time(), Some(1_577_836_800));
/// ```
///
/// Two tagged messages are equal when their messages are and their TAG
/// blocks were sent as the same bytes, so one report heard by two
/// receivers gives two tagged messages that differ.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TaggedAisMessage {
    /// The decoded message, as
    /// [`AisFragmentParser::next_message`] yields it.
    pub message: AisMessage,
    /// The TAG block runs of the lines that carried the message, back
    /// to back: what [`ReassembledPayload`] held.
    tag_blocks: Vec<u8>,
}

impl TaggedAisMessage {
    /// The TAG blocks of the lines that carried the message, read as
    /// one run. Empty when none of those lines had a TAG block.
    ///
    /// Each fragment of the message brings the TAG block run of its
    /// line. A fragment whose line is in a TAG block group brings the
    /// runs of every line of the group instead, in the order sent: of
    /// its lone TAG block runs and of its sentences that are not AIS
    /// too. A group stands once for a message, however many fragments
    /// of the message it holds, and whole for each message in it. What
    /// the fragments bring stands in the order
    /// [`ReassembledPayload::tag_blocks`] gives.
    ///
    /// The readers are those of [`TagBlocks`], which say how a run
    /// answers for a TAG block field it holds more than once. So
    /// `source()` and `unix_time()` read an `s:` and a `c:` that one
    /// line of the group alone carried.
    #[must_use]
    pub fn tag_blocks(&self) -> TagBlocks<'_> {
        read_held_runs(&self.tag_blocks)
    }
}

/// Feed the fragment that the sentence `raw` holds to `reassembler`.
/// Both pulls call it; like [`finish_assembled`], it takes only concrete
/// types.
fn feed_sentence(
    reassembler: &mut AisReassembler,
    raw: &RawSentence<'_>,
) -> Result<Option<ReassembledPayload>, AisError> {
    let header = parse_aivdm_wrapper(raw)?;
    reassembler.feed_fragment(&header)
}

/// Feed every sentence of the complete TAG block group `group` to
/// `reassembler`, and queue on `ready` what each gives: a message, the
/// error of the sentence, and after either the records of the partials
/// it discarded. A line with no sentence gives nothing.
///
/// A fragment brings the TAG blocks of the whole group, every line of
/// it, to its message: see [`TaggedAisMessage::tag_blocks`].
fn take_group(
    group: &TagBlockGroup,
    reassembler: &mut AisReassembler,
    ready: &mut VecDeque<Result<TaggedAisMessage, AisError>>,
    options: &AisDecodeOptions,
) {
    let mut runs = Vec::new();
    for line in group.lines() {
        runs.extend_from_slice(line.tag_blocks().as_bytes());
    }
    let group_run = read_held_runs(&runs);

    // The messages of several fragments that already have the run of
    // this group: see `claim_the_run`.
    let mut have_the_run: Vec<(Option<u8>, Option<u8>)> = Vec::new();
    for line in group.lines() {
        let Line::Sentence(raw) = line else {
            continue;
        };
        match parse_aivdm_wrapper(&raw) {
            Ok(mut header) => {
                header.tag_blocks = if claim_the_run(&header, &mut have_the_run) {
                    group_run
                } else {
                    TagBlocks::default()
                };
                match reassembler.feed_fragment(&header) {
                    Ok(Some(assembled)) => ready.push_back(finish_tagged(assembled, options)),
                    Ok(None) => {}
                    Err(e) => ready.push_back(Err(e)),
                }
            }
            Err(e) => ready.push_back(Err(e)),
        }
        while let Some(err) = reassembler.take_pending_error() {
            ready.push_back(Err(err));
        }
    }
}

/// Note that the message of the fragment `header` has the TAG block run
/// of the group being taken, and return whether the fragment is the one
/// that brings it: it is unless an earlier fragment of the same message,
/// in the same group, already did.
///
/// `have_the_run` holds those messages by the key the reassembler knows
/// a partial by, channel and sequential id. A first fragment opens a
/// new message, whatever the key held before, and a message of one
/// fragment shares its key with no other line.
fn claim_the_run(
    header: &AivdmHeader<'_>,
    have_the_run: &mut Vec<(Option<u8>, Option<u8>)>,
) -> bool {
    if header.fragment_count <= 1 {
        return true;
    }
    let key = (header.channel, header.sequential_id);
    let had_it = have_the_run.contains(&key);
    if !had_it {
        have_the_run.push(key);
    }
    header.fragment_number <= 1 || !had_it
}

/// Decode a reassembled armored payload into a typed [`AisMessage`].
///
/// Takes only concrete types (no HRTB), so `next_message` can call it:
/// rustc rejects a `for<'a> SentenceSource<Item<'a> = RawSentence<'a>>`-
/// bounded method that calls another function sharing the bound
/// ("P does not live long enough").
fn finish_assembled(
    assembled: &ReassembledPayload,
    options: &AisDecodeOptions,
) -> Result<AisMessage, AisError> {
    let (bits, total_bits) = armor::decode(&assembled.payload, assembled.fill_bits)?;
    decode_message_with(&bits, total_bits, assembled.is_own_ship, options)
}

/// Decode a reassembled armored payload into a [`TaggedAisMessage`],
/// which takes over its TAG blocks.
fn finish_tagged(
    assembled: ReassembledPayload,
    options: &AisDecodeOptions,
) -> Result<TaggedAisMessage, AisError> {
    let message = finish_assembled(&assembled, options)?;
    Ok(TaggedAisMessage {
        message,
        tag_blocks: assembled.tag_blocks,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use alloc::vec::Vec;

    use marlin_nmea_envelope::{
        ChecksumPolicy, DiscardedGroup, EnvelopeError, EnvelopeGroupError, GroupDiscardCause,
        OneShot, Parser, Streaming, DEFAULT_MAX_GROUP_LINES, DEFAULT_MAX_OPEN_GROUPS,
    };

    use super::*;
    use crate::{
        testing::{armor_encode, build_aivdm, tag_block, BitWriter},
        AisMessageBody, DiscardCause,
    };

    // -----------------------------------------------------------------
    // Single-fragment happy path through OneShot
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_single_fragment_classic_type1() {
        let mut p = AisFragmentParser::new(OneShot::new());
        let sentence = build_aivdm(1, 1, None, Some(b'A'), b"13aGmP0P00PD;88MD5MTDww@2<0L", 0);
        p.feed(&sentence);
        let msg = p.next_message().unwrap().unwrap();
        match msg.body {
            AisMessageBody::Type1(pra) => assert_eq!(pra.mmsi, 244_708_736),
            other => panic!("expected Type1, got {other:?}"),
        }
        assert!(!msg.is_own_ship);
    }

    #[test]
    fn one_shot_truncated_frame_is_an_envelope_error_and_the_next_frame_decodes() {
        let mut p = AisFragmentParser::new(OneShot::new());
        let sentence = build_aivdm(1, 1, None, Some(b'A'), b"13aGmP0P00PD;88MD5MTDww@2<0L", 0);
        let cut_before_the_star = &sentence[..sentence.len() - 3];

        p.feed(cut_before_the_star);
        match p.next_message().unwrap() {
            Err(AisError::Envelope(EnvelopeError::MissingChecksumDelimiter)) => {}
            other => panic!("expected MissingChecksumDelimiter, got {other:?}"),
        }

        p.feed(&sentence);
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type1(_)));
    }

    #[test]
    fn one_shot_decodes_a_sentence_after_two_tag_blocks() {
        let mut frame = tag_block(b"c:1577836800");
        frame.extend_from_slice(&tag_block(b"s:relay"));
        frame.extend_from_slice(&build_aivdm(
            1,
            1,
            None,
            Some(b'A'),
            b"13aGmP0P00PD;88MD5MTDww@2<0L",
            0,
        ));

        let mut p = AisFragmentParser::new(OneShot::new());
        p.feed(&frame);
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type1(_)));
    }

    // -----------------------------------------------------------------
    // Decode options
    // -----------------------------------------------------------------

    /// A Type 18 one armor character short of its 168-bit floor.
    const TYPE18_162_BITS: &[u8] = b"B3u?640000CVgO8l;8Md6GqUoP0";

    #[test]
    fn default_options_reject_a_short_payload() {
        let mut p = AisFragmentParser::new(OneShot::new());
        assert_eq!(p.options(), &AisDecodeOptions::default());
        p.feed(&build_aivdm(1, 1, None, Some(b'A'), TYPE18_162_BITS, 0));
        assert_eq!(
            p.next_message(),
            Some(Err(AisError::PayloadBelowFloor {
                msg_type: 18,
                floor_bits: 168,
                total_bits: 162
            }))
        );
    }

    #[test]
    fn with_options_pads_a_short_payload() {
        let options = AisDecodeOptions::default()
            .with_short_payload(crate::ShortPayload::Pad { max_bits: 6 });
        let mut p = AisFragmentParser::with_options(OneShot::new(), options);
        assert_eq!(p.options(), &options);
        p.feed(&build_aivdm(1, 1, None, Some(b'A'), TYPE18_162_BITS, 0));
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type18(_)));
        assert_eq!(
            msg.corrections,
            [crate::AisCorrection::PaddedShort {
                floor_bits: 168,
                total_bits: 162
            }]
        );
    }

    #[test]
    fn set_options_applies_to_a_reassembled_message() {
        // A Type 5 of 424 bits plus one trailing armor character.
        let (frag_a, mut frag_b, fill) = crate::testing::type5_fragments(5_000_005);
        frag_b.push(b'0');
        let mut p = AisFragmentParser::with_reassembler(Streaming::new(), AisReassembler::new());
        p.set_options(AisDecodeOptions::default().with_long_payload(crate::LongPayload::Reject));
        let mut feed = build_aivdm(2, 1, Some(3), Some(b'A'), &frag_a, 0);
        feed.extend_from_slice(b"\r\n");
        feed.extend_from_slice(&build_aivdm(2, 2, Some(3), Some(b'A'), &frag_b, fill));
        feed.extend_from_slice(b"\r\n");
        p.feed(&feed);
        assert_eq!(
            p.next_message(),
            Some(Err(AisError::PayloadAboveCeiling {
                msg_type: 5,
                ceiling_bits: 424,
                total_bits: 430
            }))
        );
    }

    #[test]
    fn the_options_apply_to_the_tagged_pull() {
        // A Type 18 one armor character short, alone and as the one line
        // of a TAG block group: the two paths of the tagged pull.
        let short = b"!AIVDM,1,1,,A,B3u?640000CVgO8l;8Md6GqUoP0,0*06\r\n";
        let mut grouped = crate::testing::tag_block(b"g:1-1-7");
        grouped.extend_from_slice(short);
        let options = AisDecodeOptions::default()
            .with_short_payload(crate::ShortPayload::Pad { max_bits: 6 });

        for feed in [short.as_slice(), &grouped] {
            let mut p = AisFragmentParser::with_options(OneShot::new(), options);
            p.feed(feed);
            let tagged = p.next_tagged_message().unwrap().unwrap();
            assert_eq!(
                tagged.message.corrections,
                [crate::AisCorrection::PaddedShort {
                    floor_bits: 168,
                    total_bits: 162
                }]
            );
        }
    }

    // -----------------------------------------------------------------
    // AIVDO → is_own_ship true
    // -----------------------------------------------------------------

    #[test]
    fn one_shot_aivdo_sets_is_own_ship() {
        let mut p = AisFragmentParser::new(OneShot::new());
        p.feed(&crate::testing::build_with_address(
            b"!",
            b"AIVDO",
            b"1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0",
        ));
        let msg = p.next_message().unwrap().unwrap();
        assert!(msg.is_own_ship);
    }

    // -----------------------------------------------------------------
    // Streaming mode — multiple sentences in one feed
    // -----------------------------------------------------------------

    #[test]
    fn streaming_decodes_multiple_single_fragment_sentences_per_feed() {
        let mut p = AisFragmentParser::new(Streaming::new());
        let s1 = build_aivdm(1, 1, None, Some(b'A'), b"13aGmP0P00PD;88MD5MTDww@2<0L", 0);
        let s2 = build_aivdm(1, 1, None, Some(b'A'), b"13aGmP0P00PD;88MD5MTDww@2<0L", 0);
        let mut combined = Vec::new();
        combined.extend_from_slice(&s1);
        combined.extend_from_slice(b"\r\n");
        combined.extend_from_slice(&s2);
        combined.extend_from_slice(b"\r\n");
        p.feed(&combined);

        let mut count = 0;
        while let Some(r) = p.next_message() {
            r.unwrap();
            count += 1;
        }
        assert_eq!(count, 2);
    }

    // -----------------------------------------------------------------
    // Multi-sentence reassembly: classic Type 5 captured pair.
    // AIVDM payloads taken from the gpsd AIS test corpus (public domain).
    // -----------------------------------------------------------------
    //
    // These are well-known public-sample fragments for a Type 5 static-
    // and-voyage report. Reassembled they produce a single valid
    // 424-bit Type 5 payload; we just need to confirm the reassembly
    // path yields Type5 (not an error).
    const TYPE5_FRAG_A: &[u8] = b"55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53";
    const TYPE5_FRAG_B: &[u8] = b"1CQWBDhH888888888880";

    #[test]
    fn streaming_reassembles_two_fragment_type5() {
        let mut p = AisFragmentParser::new(Streaming::new());
        let frag1 = build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0);
        let frag2 = build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2);
        let mut combined = Vec::new();
        combined.extend_from_slice(&frag1);
        combined.extend_from_slice(b"\r\n");
        combined.extend_from_slice(&frag2);
        combined.extend_from_slice(b"\r\n");
        p.feed(&combined);

        let msg = p.next_message().unwrap().unwrap();
        match msg.body {
            AisMessageBody::Type5(_) => {}
            other => panic!("expected Type5 after reassembly, got {other:?}"),
        }
        // No residual message after the reassembled one.
        assert!(p.next_message().is_none());
    }

    #[test]
    fn a_reassembled_message_carries_its_repeat_indicator() {
        // A 424-bit Type 5 with repeat indicator 2, armored and cut
        // into two fragments.
        let mut w = BitWriter::new();
        w.u(6, 5);
        w.u(2, 2);
        w.u(30, 257_123_456);
        for _ in 0..6 {
            w.u(64, 0);
        }
        w.u(2, 0);
        let (bits, total_bits) = w.finish();
        let (payload, fill_bits) = armor_encode(&bits, total_bits);
        let (first, second) = payload.split_at(40);

        let mut p = AisFragmentParser::new(Streaming::new());
        p.feed(&build_aivdm(2, 1, Some(3), Some(b'A'), first, 0));
        p.feed(b"\r\n");
        p.feed(&build_aivdm(2, 2, Some(3), Some(b'A'), second, fill_bits));
        p.feed(b"\r\n");

        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type5(_)));
        assert_eq!(msg.repeat_indicator, 2);
    }

    // -----------------------------------------------------------------
    // Multi-fragment fed across two feeds (simulating a slow UDP /
    // serial arrival) — wrapper must hold state across feed calls.
    // -----------------------------------------------------------------

    #[test]
    fn streaming_holds_state_across_feeds_for_multi_fragment() {
        let mut p = AisFragmentParser::new(Streaming::new());
        let frag1 = build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0);
        let frag2 = build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2);

        p.feed(&frag1);
        p.feed(b"\r\n");
        // First fragment accepted; no complete message yet.
        assert!(p.next_message().is_none());

        p.feed(&frag2);
        p.feed(b"\r\n");
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type5(_)));
    }

    // -----------------------------------------------------------------
    // Out-of-order fragment surfaces ReassemblyOutOfOrder
    // -----------------------------------------------------------------

    #[test]
    fn streaming_out_of_order_fragment_surfaces_error() {
        let mut p = AisFragmentParser::new(Streaming::new());
        // Fragment 1 of 2 arrives, followed directly by fragment 3 of 2
        // (nonsense) — the wrapper should surface MalformedWrapper
        // (caught by reassembler's frag_num > frag_count check).
        let frag1 = build_aivdm(2, 1, Some(4), Some(b'A'), b"AA", 0);
        let frag_bad = build_aivdm(2, 3, Some(4), Some(b'A'), b"BB", 0);
        let mut combined = Vec::new();
        combined.extend_from_slice(&frag1);
        combined.extend_from_slice(b"\r\n");
        combined.extend_from_slice(&frag_bad);
        combined.extend_from_slice(b"\r\n");
        p.feed(&combined);

        // First message: fragment 1 accepted, no complete message
        // available. Loop drains the bad second fragment next and
        // yields the error.
        match p.next_message().unwrap() {
            Err(AisError::MalformedWrapper) => {}
            other => panic!("expected MalformedWrapper, got {other:?}"),
        }
    }

    #[test]
    fn streaming_skipped_fragment_surfaces_out_of_order() {
        let mut p = AisFragmentParser::new(Streaming::new());
        // Fragment 1 of 3, then fragment 3 of 3 — the middle is missing.
        let frag1 = build_aivdm(3, 1, Some(4), Some(b'A'), b"AA", 0);
        let frag3 = build_aivdm(3, 3, Some(4), Some(b'A'), b"CC", 0);
        let mut combined = Vec::new();
        combined.extend_from_slice(&frag1);
        combined.extend_from_slice(b"\r\n");
        combined.extend_from_slice(&frag3);
        combined.extend_from_slice(b"\r\n");
        p.feed(&combined);

        // Two results: the error for fragment 3, then the record of the
        // partial it discarded, which held one fragment.
        assert_eq!(p.next_message(), Some(Err(AisError::ReassemblyOutOfOrder)));
        match p.next_message() {
            Some(Err(AisError::ReassemblyDiscarded(d))) => {
                assert_eq!(d.cause, DiscardCause::OutOfOrder);
                assert_eq!(d.fragments, 1);
                assert_eq!(d.channel, Some(b'A'));
                assert_eq!(d.sequential_id, 4);
            }
            other => panic!("expected ReassemblyDiscarded, got {other:?}"),
        }
        assert!(p.next_message().is_none());
    }

    #[test]
    fn streaming_replacement_surfaces_a_record_and_the_new_message_completes() {
        let mut p = AisFragmentParser::new(Streaming::new());
        // Fragment 1 twice on (A, 6): the second replaces the first's
        // partial, then completes with fragment 2.
        let frag1 = build_aivdm(2, 1, Some(6), Some(b'A'), TYPE5_FRAG_A, 0);
        let frag2 = build_aivdm(2, 2, Some(6), Some(b'A'), TYPE5_FRAG_B, 2);
        let mut combined = Vec::new();
        for frag in [&frag1, &frag1, &frag2] {
            combined.extend_from_slice(frag);
            combined.extend_from_slice(b"\r\n");
        }
        p.feed(&combined);

        match p.next_message() {
            Some(Err(AisError::ReassemblyDiscarded(d))) => {
                assert_eq!(d.cause, DiscardCause::Replaced);
                assert_eq!(d.fragments, 1);
            }
            other => panic!("expected ReassemblyDiscarded, got {other:?}"),
        }
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type5(_)));
        assert!(p.next_message().is_none());
    }

    // -----------------------------------------------------------------
    // Same sequential id on the other channel is a different key
    // -----------------------------------------------------------------

    #[test]
    fn streaming_fragment_on_other_channel_is_out_of_order_and_keeps_partial() {
        let mut p = AisFragmentParser::new(Streaming::new());
        // Fragment 1 on A, fragment 2 on B: (B, 6) has no partial, so the
        // B fragment is stray. The (A, 6) partial survives and completes.
        let frag1_a = build_aivdm(2, 1, Some(6), Some(b'A'), TYPE5_FRAG_A, 0);
        let frag2_b = build_aivdm(2, 2, Some(6), Some(b'B'), TYPE5_FRAG_B, 2);
        let frag2_a = build_aivdm(2, 2, Some(6), Some(b'A'), TYPE5_FRAG_B, 2);
        let mut combined = Vec::new();
        for frag in [&frag1_a, &frag2_b, &frag2_a] {
            combined.extend_from_slice(frag);
            combined.extend_from_slice(b"\r\n");
        }
        p.feed(&combined);

        match p.next_message().unwrap() {
            Err(AisError::ReassemblyOutOfOrder) => {}
            other => panic!("expected ReassemblyOutOfOrder, got {other:?}"),
        }
        match p.next_message().unwrap() {
            Ok(AisMessage {
                body: AisMessageBody::Type5(_),
                ..
            }) => {}
            other => panic!("expected Type5, got {other:?}"),
        }
        assert!(p.next_message().is_none());
    }

    #[test]
    fn streaming_same_sequence_id_on_both_channels_completes_both() {
        // Regression for the 0.2.0 reassembly-key fix, end to end:
        // (1,A), (1,B), (2,B), (2,A) with the same sequential id yield two
        // Type 5 messages and no errors.
        let mut p = AisFragmentParser::new(Streaming::new());
        let frags = [
            build_aivdm(2, 1, Some(7), Some(b'A'), TYPE5_FRAG_A, 0),
            build_aivdm(2, 1, Some(7), Some(b'B'), TYPE5_FRAG_A, 0),
            build_aivdm(2, 2, Some(7), Some(b'B'), TYPE5_FRAG_B, 2),
            build_aivdm(2, 2, Some(7), Some(b'A'), TYPE5_FRAG_B, 2),
        ];
        let mut combined = Vec::new();
        for frag in &frags {
            combined.extend_from_slice(frag);
            combined.extend_from_slice(b"\r\n");
        }
        p.feed(&combined);

        for _ in 0..2 {
            match p.next_message().unwrap() {
                Ok(AisMessage {
                    body: AisMessageBody::Type5(_),
                    ..
                }) => {}
                other => panic!("expected Type5, got {other:?}"),
            }
        }
        assert!(p.next_message().is_none());
    }

    // -----------------------------------------------------------------
    // Envelope-level error is forwarded through the wrapper
    // -----------------------------------------------------------------

    #[test]
    fn streaming_forwards_envelope_checksum_error() {
        let mut p = AisFragmentParser::new(Streaming::new());
        // Hand-built AIVDM with a deliberately wrong checksum.
        p.feed(b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*FF\r\n");
        match p.next_message().unwrap() {
            Err(AisError::Envelope(_)) => {}
            other => panic!("expected Envelope(_), got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Non-AIS sentence in the stream is surfaced, stream recovers
    // -----------------------------------------------------------------

    #[test]
    fn streaming_surfaces_non_ais_sentence_error_and_recovers() {
        let mut p = AisFragmentParser::new(Streaming::new());
        let gga =
            crate::testing::build_with_address(b"$", b"GPGGA", b"1,2,3,4,5,6,7,8,9,10,11,12,13,14");
        let ais = build_aivdm(1, 1, None, Some(b'A'), b"13aGmP0P00PD;88MD5MTDww@2<0L", 0);
        let mut combined = Vec::new();
        combined.extend_from_slice(&gga);
        combined.extend_from_slice(b"\r\n");
        combined.extend_from_slice(&ais);
        combined.extend_from_slice(b"\r\n");
        p.feed(&combined);

        match p.next_message().unwrap() {
            Err(AisError::NotAnAisSentence) => {}
            other => panic!("expected NotAnAisSentence, got {other:?}"),
        }
        // The next call succeeds: stream recovered.
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type1(_)));
    }

    // -----------------------------------------------------------------
    // None on empty / partial buffer
    // -----------------------------------------------------------------

    #[test]
    fn streaming_returns_none_on_empty_buffer() {
        let mut p = AisFragmentParser::new(Streaming::new());
        assert!(p.next_message().is_none());
    }

    #[test]
    fn streaming_returns_none_on_partial_sentence() {
        let mut p = AisFragmentParser::new(Streaming::new());
        p.feed(b"!AIVDM,1,1,,A,13aGmP0P"); // no `*hh` yet
        assert!(p.next_message().is_none());
    }

    // -----------------------------------------------------------------
    // The tagged pull
    // -----------------------------------------------------------------

    const TYPE1: &[u8] = b"13aGmP0P00PD;88MD5MTDww@2<0L";

    /// A frame: a TAG block for each of `contents`, then `sentence`.
    fn tagged_frame(contents: &[&[u8]], sentence: &[u8]) -> Vec<u8> {
        let mut frame = Vec::new();
        for content in contents {
            frame.extend_from_slice(&tag_block(content));
        }
        frame.extend_from_slice(sentence);
        frame
    }

    /// The frames as one stream, a line end after each.
    fn stream(frames: &[&[u8]]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for frame in frames {
            bytes.extend_from_slice(frame);
            bytes.extend_from_slice(b"\r\n");
        }
        bytes
    }

    /// Every result of the tagged pull for `frames`, fed one frame at a
    /// time to a source that takes one line for each feed.
    fn tagged_results_frame_by_frame<P: LineSource>(
        inner: P,
        frames: &[&[u8]],
    ) -> Vec<Result<TaggedAisMessage, AisError>> {
        let mut parser = AisFragmentParser::new(inner);
        let mut results = Vec::new();
        for frame in frames {
            parser.feed(frame);
            while let Some(result) = parser.next_tagged_message() {
                results.push(result);
            }
        }
        results
    }

    /// Every result of the tagged pull for `frames`, fed as one stream
    /// to a source that scans for lines.
    fn tagged_results_as_a_stream<P: LineSource>(
        inner: P,
        frames: &[&[u8]],
    ) -> Vec<Result<TaggedAisMessage, AisError>> {
        let mut parser = AisFragmentParser::new(inner);
        parser.feed(&stream(frames));
        let mut results = Vec::new();
        while let Some(result) = parser.next_tagged_message() {
            results.push(result);
        }
        results
    }

    /// The results of the tagged pull for `frames` from each source:
    /// `OneShot`, `Streaming`, and `Parser` in both modes.
    fn tagged_results_of_each_source(
        frames: &[&[u8]],
    ) -> [Vec<Result<TaggedAisMessage, AisError>>; 4] {
        [
            tagged_results_frame_by_frame(OneShot::new(), frames),
            tagged_results_frame_by_frame(Parser::one_shot(), frames),
            tagged_results_as_a_stream(Streaming::new(), frames),
            tagged_results_as_a_stream(Parser::streaming(), frames),
        ]
    }

    /// The results of the tagged pull for `frames` fed as one stream,
    /// from `Streaming` and from `Parser` in that mode: every line is
    /// buffered before the first pull.
    fn tagged_results_as_streams_of_each_source(
        frames: &[&[u8]],
    ) -> [Vec<Result<TaggedAisMessage, AisError>>; 2] {
        [
            tagged_results_as_a_stream(Streaming::new(), frames),
            tagged_results_as_a_stream(Parser::streaming(), frames),
        ]
    }

    /// The content of each TAG block of a tagged message, in order.
    fn tag_block_contents(tagged: &TaggedAisMessage) -> Vec<&[u8]> {
        tagged.tag_blocks().iter().map(|t| t.content).collect()
    }

    #[test]
    fn the_tagged_pull_yields_a_message_with_the_run_of_its_sentence() {
        let sentence = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let frame = tagged_frame(&[b"s:r1,c:1577836800"], &sentence);

        let mut plain = AisFragmentParser::new(OneShot::new());
        plain.feed(&frame);
        let message = plain.next_message().unwrap().unwrap();

        for results in tagged_results_of_each_source(&[&frame]) {
            let [Ok(tagged)] = results.as_slice() else {
                panic!("expected one message, got {results:?}");
            };
            assert_eq!(tagged.message, message);
            assert_eq!(
                tagged.tag_blocks().as_bytes(),
                tag_block(b"s:r1,c:1577836800")
            );
            assert_eq!(tagged.tag_blocks().source(), Some(b"r1".as_slice()));
            assert_eq!(tagged.tag_blocks().unix_time(), Some(1_577_836_800));
        }
    }

    #[test]
    fn the_tagged_pull_yields_an_untagged_message_with_an_empty_run() {
        let frame = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);

        for results in tagged_results_of_each_source(&[&frame]) {
            let [Ok(tagged)] = results.as_slice() else {
                panic!("expected one message, got {results:?}");
            };
            assert!(matches!(tagged.message.body, AisMessageBody::Type1(_)));
            assert!(tagged.tag_blocks().is_empty());
        }
    }

    #[test]
    fn a_message_of_two_fragments_comes_with_the_tag_blocks_of_both() {
        let first = tagged_frame(
            &[b"c:100"],
            &build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let second = tagged_frame(
            &[b"c:200"],
            &build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );

        for results in tagged_results_of_each_source(&[&first, &second]) {
            let [Ok(tagged)] = results.as_slice() else {
                panic!("expected one message, got {results:?}");
            };
            assert!(matches!(tagged.message.body, AisMessageBody::Type5(_)));
            assert_eq!(tag_block_contents(tagged), [b"c:100".as_slice(), b"c:200"]);
            // The last `c:` is the completing fragment's.
            assert_eq!(tagged.tag_blocks().unix_time(), Some(200));
        }
    }

    #[test]
    fn a_lone_tag_block_run_yields_nothing_and_joins_no_message() {
        let lone = tag_block(b"c:5");
        let sentence = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);

        for results in tagged_results_of_each_source(&[&lone, &sentence]) {
            let [Ok(tagged)] = results.as_slice() else {
                panic!("expected one message, got {results:?}");
            };
            assert!(tagged.tag_blocks().is_empty());
        }
    }

    /// Frames that give an error of each layer and two messages: a
    /// sentence that is not AIS, one with a wrong checksum, a wrapper
    /// with too few fields, a payload too short to decode, a lone TAG
    /// block run, a fragment out of order on an open partial, a
    /// replacement, a message of two fragments and one of a single
    /// fragment. No timeout and no eviction: those have tests of their
    /// own.
    fn frames_of_errors_and_messages() -> Vec<Vec<u8>> {
        let not_ais = crate::testing::build_with_address(b"$", b"GPGGA", b"1,2,3");
        let wrong_checksum = b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*FF".to_vec();
        let short_wrapper = crate::testing::build_with_address(b"!", b"AIVDM", b"1,1");
        alloc::vec![
            not_ais,
            wrong_checksum,
            short_wrapper,
            build_aivdm(1, 1, None, Some(b'A'), b"13", 0),
            tag_block(b"c:5"),
            build_aivdm(3, 1, Some(4), Some(b'A'), b"AA", 0),
            build_aivdm(3, 3, Some(4), Some(b'A'), b"CC", 0),
            build_aivdm(2, 1, Some(6), Some(b'A'), b"XX", 0),
            tagged_frame(
                &[b"c:100"],
                &build_aivdm(2, 1, Some(6), Some(b'A'), TYPE5_FRAG_A, 0)
            ),
            build_aivdm(2, 2, Some(6), Some(b'A'), TYPE5_FRAG_B, 2),
            tagged_frame(&[b"s:r1"], &build_aivdm(1, 1, None, Some(b'B'), TYPE1, 0)),
        ]
    }

    #[test]
    fn the_tagged_pull_answers_as_next_message_does_in_the_same_order() {
        let frames = frames_of_errors_and_messages();
        let frames: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();

        let mut plain = AisFragmentParser::new(Streaming::new());
        plain.feed(&stream(&frames));
        let mut expected = Vec::new();
        while let Some(result) = plain.next_message() {
            expected.push(result);
        }
        // Four errors of a sentence, an error and a record for the
        // fragment out of order, a record for the replacement, and two
        // messages. The lone run yields nothing.
        assert_eq!(expected.len(), 9);
        assert_eq!(expected.iter().filter(|result| result.is_ok()).count(), 2);

        for results in tagged_results_of_each_source(&frames) {
            let messages: Vec<Result<AisMessage, AisError>> = results
                .into_iter()
                .map(|result| result.map(|tagged| tagged.message))
                .collect();
            assert_eq!(messages, expected);
        }
    }

    #[test]
    fn the_tagged_pull_yields_a_queued_record_before_the_message_of_the_next_line() {
        // Fragment 3 of 3 breaks the partial that fragment 1 opened;
        // the line after it completes a message at once.
        let first = build_aivdm(3, 1, Some(4), Some(b'A'), b"AA", 0);
        let skipping = build_aivdm(3, 3, Some(4), Some(b'A'), b"CC", 0);
        let single = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);

        for results in tagged_results_as_streams_of_each_source(&[&first, &skipping, &single]) {
            let [Err(AisError::ReassemblyOutOfOrder), Err(AisError::ReassemblyDiscarded(record)), Ok(_)] =
                results.as_slice()
            else {
                panic!("expected an error, a record and a message, got {results:?}");
            };
            assert_eq!(record.cause, DiscardCause::OutOfOrder);
        }
    }

    #[test]
    fn the_tagged_pull_yields_the_record_of_a_timeout_before_the_next_message() {
        let reassembler = AisReassembler::with_timeout_ms(4, 10);
        let mut p = AisFragmentParser::with_reassembler(Streaming::new(), reassembler);

        p.tick(0);
        p.feed(&stream(&[&build_aivdm(
            2,
            1,
            Some(1),
            Some(b'A'),
            b"aa",
            0,
        )]));
        assert!(p.next_tagged_message().is_none());

        p.tick(100);
        p.feed(&stream(&[&build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0)]));
        match p.next_tagged_message() {
            Some(Err(AisError::ReassemblyDiscarded(record))) => {
                assert_eq!(record.cause, DiscardCause::TimedOut);
            }
            other => panic!("expected the record of the timeout, got {other:?}"),
        }
        assert!(matches!(p.next_tagged_message(), Some(Ok(_))));
        assert!(p.next_tagged_message().is_none());
    }

    #[test]
    fn a_discarded_partial_leaves_no_tag_block_to_the_message_after_it() {
        // The partial with `s:old` is replaced; the message that
        // completes on its key comes with its own TAG blocks alone.
        let cut_short = tagged_frame(
            &[b"s:old"],
            &build_aivdm(2, 1, Some(6), Some(b'A'), b"XX", 0),
        );
        let first = tagged_frame(
            &[b"s:new"],
            &build_aivdm(2, 1, Some(6), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let second = build_aivdm(2, 2, Some(6), Some(b'A'), TYPE5_FRAG_B, 2);

        for results in tagged_results_of_each_source(&[&cut_short, &first, &second]) {
            let [Err(AisError::ReassemblyDiscarded(record)), Ok(tagged)] = results.as_slice()
            else {
                panic!("expected a record and a message, got {results:?}");
            };
            assert_eq!(record.cause, DiscardCause::Replaced);
            assert_eq!(tag_block_contents(tagged), [b"s:new".as_slice()]);
        }
    }

    // -----------------------------------------------------------------
    // TAG block groups in the tagged pull
    // -----------------------------------------------------------------

    /// A sentence that is not AIS, as a feed puts one beside the
    /// fragments of a message in a TAG block group.
    fn status_sentence() -> Vec<u8> {
        crate::testing::build_with_address(b"$", b"SAVSI", b"r1,3")
    }

    /// The one message `results` holds, or a panic that shows them.
    fn the_one_message(results: &[Result<TaggedAisMessage, AisError>]) -> &TaggedAisMessage {
        let [Ok(tagged)] = results else {
            panic!("expected one message, got {results:?}");
        };
        tagged
    }

    #[test]
    fn a_grouped_message_reads_the_fields_that_only_its_first_line_carried() {
        let first = tagged_frame(
            &[b"g:1-2-7,s:r1,c:100"],
            &build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let second = tagged_frame(
            &[b"g:2-2-7"],
            &build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );

        for results in tagged_results_of_each_source(&[&first, &second]) {
            let tagged = the_one_message(&results);
            assert!(matches!(tagged.message.body, AisMessageBody::Type5(_)));
            assert_eq!(tagged.tag_blocks().source(), Some(b"r1".as_slice()));
            assert_eq!(tagged.tag_blocks().unix_time(), Some(100));
        }
    }

    #[test]
    fn a_source_with_an_optional_checksum_gives_the_parser_sentences_that_have_none() {
        // The checksum policy is the source's: the parser has none. The
        // two fragments are sent with no checksum, in one group.
        let without_checksum =
            |sentence: Vec<u8>| sentence[..sentence.len() - b"*hh".len()].to_vec();
        let first = tagged_frame(
            &[b"g:1-2-7,s:r1,c:100"],
            &without_checksum(build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0)),
        );
        let second = tagged_frame(
            &[b"g:2-2-7"],
            &without_checksum(build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2)),
        );
        let bytes = stream(&[&first, &second]);
        let source = || Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);

        let mut by_message = AisFragmentParser::new(source());
        by_message.feed(&bytes);
        let message = by_message.next_message().unwrap().unwrap();
        assert!(matches!(message.body, AisMessageBody::Type5(_)));

        let mut by_tagged_message = AisFragmentParser::new(source());
        by_tagged_message.feed(&bytes);
        let tagged = by_tagged_message.next_tagged_message().unwrap().unwrap();
        assert!(matches!(tagged.message.body, AisMessageBody::Type5(_)));
        assert_eq!(tagged.tag_blocks().source(), Some(b"r1".as_slice()));

        // With the checksum required, each is an error of the envelope.
        let mut required = AisFragmentParser::new(Streaming::new());
        required.feed(&bytes);
        for _fragment in [&first, &second] {
            assert!(matches!(
                required.next_message(),
                Some(Err(AisError::Envelope(
                    EnvelopeError::MissingChecksumDelimiter
                )))
            ));
        }
        assert!(required.next_message().is_none());
    }

    #[test]
    fn a_grouped_message_comes_with_the_tag_blocks_of_every_line_of_its_group_once() {
        // The shape of a USCG NAIS feed: two fragments and a status
        // sentence in one group.
        let first = tagged_frame(
            &[b"g:1-3-7,s:r1,c:100"],
            &build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let second = tagged_frame(
            &[b"g:2-3-7"],
            &build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );
        let status = tagged_frame(&[b"g:3-3-7,n:5"], &status_sentence());

        for results in tagged_results_of_each_source(&[&first, &second, &status]) {
            let [Ok(tagged), Err(AisError::NotAnAisSentence)] = results.as_slice() else {
                panic!("expected a message and the status sentence's error, got {results:?}");
            };
            assert!(matches!(tagged.message.body, AisMessageBody::Type5(_)));
            assert_eq!(
                tag_block_contents(tagged),
                [b"g:1-3-7,s:r1,c:100".as_slice(), b"g:2-3-7", b"g:3-3-7,n:5"]
            );
        }
    }

    #[test]
    fn a_lone_run_of_a_group_gives_its_tag_blocks_and_yields_nothing_itself() {
        // The shape of NMEA 0183 4.10 (7.11): the fields on a line of
        // their own, then the sentence.
        let lone = tag_block(b"g:1-2-7,s:r1,c:100");
        let sentence = tagged_frame(
            &[b"g:2-2-7"],
            &build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0),
        );

        for results in tagged_results_of_each_source(&[&lone, &sentence]) {
            let tagged = the_one_message(&results);
            assert_eq!(tagged.tag_blocks().source(), Some(b"r1".as_slice()));
            assert_eq!(
                tag_block_contents(tagged),
                [b"g:1-2-7,s:r1,c:100".as_slice(), b"g:2-2-7"]
            );
        }
    }

    #[test]
    fn two_messages_of_one_group_each_come_with_the_tag_blocks_of_the_whole_group() {
        let first = tagged_frame(
            &[b"g:1-2-7,s:r1"],
            &build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0),
        );
        let second = tagged_frame(
            &[b"g:2-2-7,c:100"],
            &build_aivdm(1, 1, None, Some(b'B'), TYPE1, 0),
        );

        for results in tagged_results_of_each_source(&[&first, &second]) {
            let [Ok(one), Ok(other)] = results.as_slice() else {
                panic!("expected two messages, got {results:?}");
            };
            for tagged in [one, other] {
                assert_eq!(
                    tag_block_contents(tagged),
                    [b"g:1-2-7,s:r1".as_slice(), b"g:2-2-7,c:100"]
                );
            }
        }
    }

    #[test]
    fn a_message_whose_first_fragment_is_in_no_group_reads_that_run_then_the_group() {
        let ungrouped = tagged_frame(
            &[b"c:100"],
            &build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let lone = tag_block(b"g:1-2-9,s:r9");
        let grouped = tagged_frame(
            &[b"g:2-2-9"],
            &build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );

        for results in tagged_results_of_each_source(&[&ungrouped, &lone, &grouped]) {
            let tagged = the_one_message(&results);
            assert!(matches!(tagged.message.body, AisMessageBody::Type5(_)));
            assert_eq!(
                tag_block_contents(tagged),
                [b"c:100".as_slice(), b"g:1-2-9,s:r9", b"g:2-2-9"]
            );
        }
    }

    #[test]
    fn a_group_comes_out_with_its_last_line_after_a_message_between_its_lines() {
        let first = tagged_frame(
            &[b"g:1-2-7,s:grouped"],
            &build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0),
        );
        let between = tagged_frame(
            &[b"s:between"],
            &build_aivdm(1, 1, None, Some(b'B'), TYPE1, 0),
        );
        let last = tag_block(b"g:2-2-7");

        for results in tagged_results_of_each_source(&[&first, &between, &last]) {
            let [Ok(sooner), Ok(later)] = results.as_slice() else {
                panic!("expected two messages, got {results:?}");
            };
            assert_eq!(sooner.tag_blocks().source(), Some(b"between".as_slice()));
            assert_eq!(later.tag_blocks().source(), Some(b"grouped".as_slice()));
        }
    }

    #[test]
    fn a_fragment_out_of_order_inside_a_group_yields_its_error_then_the_record() {
        let first = tagged_frame(
            &[b"g:1-2-7"],
            &build_aivdm(3, 1, Some(4), Some(b'A'), b"AA", 0),
        );
        let skipping = tagged_frame(
            &[b"g:2-2-7"],
            &build_aivdm(3, 3, Some(4), Some(b'A'), b"CC", 0),
        );

        for results in tagged_results_of_each_source(&[&first, &skipping]) {
            let [Err(AisError::ReassemblyOutOfOrder), Err(AisError::ReassemblyDiscarded(record))] =
                results.as_slice()
            else {
                panic!("expected an error and a record, got {results:?}");
            };
            assert_eq!(record.cause, DiscardCause::OutOfOrder);
        }
    }

    #[test]
    fn a_message_that_replaces_a_partial_inside_a_group_comes_with_the_group() {
        // Two first fragments on one key in one group: the second
        // opens a new message, which has the run of the group too.
        let cut_short = tagged_frame(
            &[b"g:1-3-7,s:r1"],
            &build_aivdm(2, 1, Some(3), Some(b'A'), b"XX", 0),
        );
        let first = tagged_frame(
            &[b"g:2-3-7"],
            &build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let second = tagged_frame(
            &[b"g:3-3-7"],
            &build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );

        for results in tagged_results_of_each_source(&[&cut_short, &first, &second]) {
            let [Err(AisError::ReassemblyDiscarded(record)), Ok(tagged)] = results.as_slice()
            else {
                panic!("expected a record and a message, got {results:?}");
            };
            assert_eq!(record.cause, DiscardCause::Replaced);
            assert_eq!(
                tag_block_contents(tagged),
                [b"g:1-3-7,s:r1".as_slice(), b"g:2-3-7", b"g:3-3-7"]
            );
        }
    }

    #[test]
    fn a_message_whose_fragments_are_in_two_groups_reads_one_group_then_the_other() {
        let in_one = tagged_frame(
            &[b"g:1-1-7,s:r1"],
            &build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let in_another = tagged_frame(
            &[b"g:1-1-8,c:100"],
            &build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );

        for results in tagged_results_of_each_source(&[&in_one, &in_another]) {
            let tagged = the_one_message(&results);
            assert_eq!(
                tag_block_contents(tagged),
                [b"g:1-1-7,s:r1".as_slice(), b"g:1-1-8,c:100"]
            );
        }
    }

    #[test]
    fn messages_open_on_three_keys_each_take_the_run_of_the_group_that_ends_them() {
        // Three partials, on two channels and two sequential ids, each
        // with a `c:` of its own; one group holds the last fragment of
        // each.
        let open = |channel: u8, sequential_id: u8, content: &[u8]| {
            tagged_frame(
                &[content],
                &build_aivdm(2, 1, Some(sequential_id), Some(channel), TYPE5_FRAG_A, 0),
            )
        };
        let close = |channel: u8, sequential_id: u8, content: &[u8]| {
            tagged_frame(
                &[content],
                &build_aivdm(2, 2, Some(sequential_id), Some(channel), TYPE5_FRAG_B, 2),
            )
        };
        let frames = [
            open(b'A', 3, b"c:1"),
            open(b'B', 3, b"c:2"),
            open(b'A', 4, b"c:3"),
            close(b'A', 3, b"g:1-3-7,s:r1"),
            close(b'B', 3, b"g:2-3-7"),
            close(b'A', 4, b"g:3-3-7"),
        ];
        let frames: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();

        for results in tagged_results_of_each_source(&frames) {
            let [Ok(first), Ok(second), Ok(third)] = results.as_slice() else {
                panic!("expected three messages, got {results:?}");
            };
            for (tagged, own) in [(first, b"c:1"), (second, b"c:2"), (third, b"c:3")] {
                assert_eq!(
                    tag_block_contents(tagged),
                    [own.as_slice(), b"g:1-3-7,s:r1", b"g:2-3-7", b"g:3-3-7"]
                );
            }
        }
    }

    #[test]
    fn a_message_of_three_with_two_fragments_in_a_group_reads_the_group_once() {
        let outside = tagged_frame(
            &[b"c:1"],
            &build_aivdm(3, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0),
        );
        let second = tagged_frame(
            &[b"g:1-2-7,s:r1"],
            &build_aivdm(3, 2, Some(3), Some(b'A'), b"0", 0),
        );
        let third = tagged_frame(
            &[b"g:2-2-7"],
            &build_aivdm(3, 3, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );

        for results in tagged_results_of_each_source(&[&outside, &second, &third]) {
            let tagged = the_one_message(&results);
            assert_eq!(
                tag_block_contents(tagged),
                [b"c:1".as_slice(), b"g:1-2-7,s:r1", b"g:2-2-7"]
            );
        }
    }

    #[test]
    fn a_single_fragment_message_in_a_group_does_not_take_the_run_from_a_partial_on_its_key() {
        // The single-fragment sentence carries sequential id 3 on
        // channel A, the key of the partial that the group's last line
        // completes.
        let outside = build_aivdm(2, 1, Some(3), Some(b'A'), TYPE5_FRAG_A, 0);
        let single = tagged_frame(
            &[b"g:1-2-7,s:r1"],
            &build_aivdm(1, 1, Some(3), Some(b'A'), TYPE1, 0),
        );
        let last = tagged_frame(
            &[b"g:2-2-7"],
            &build_aivdm(2, 2, Some(3), Some(b'A'), TYPE5_FRAG_B, 2),
        );

        for results in tagged_results_of_each_source(&[&outside, &single, &last]) {
            let [Ok(one), Ok(other)] = results.as_slice() else {
                panic!("expected two messages, got {results:?}");
            };
            for tagged in [one, other] {
                assert_eq!(
                    tag_block_contents(tagged),
                    [b"g:1-2-7,s:r1".as_slice(), b"g:2-2-7"]
                );
            }
        }
    }

    #[test]
    fn what_a_complete_group_gave_comes_before_the_records_of_a_later_tick() {
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let mut p = AisFragmentParser::with_group_assembler(
            Streaming::new(),
            AisReassembler::with_timeout_ms(4, 10),
            TagBlockGroupAssembler::with_timeout_ms(16, 16, 10),
        );

        p.tick(0);
        p.feed(&stream(&[
            &build_aivdm(2, 1, Some(1), Some(b'B'), b"aa", 0),
            &tagged_frame(&[b"g:1-2-8"], &position),
            &tagged_frame(&[b"g:1-2-7"], &position),
            &tagged_frame(&[b"g:2-2-7"], &position),
        ]));
        // The first message of group 7; the second waits.
        assert!(matches!(p.next_tagged_message(), Some(Ok(_))));

        p.tick(100);
        assert!(matches!(p.next_tagged_message(), Some(Ok(_))));
        assert!(matches!(
            p.next_tagged_message(),
            Some(Err(AisError::ReassemblyDiscarded(_)))
        ));
        match p.next_tagged_message() {
            Some(Err(AisError::GroupDiscarded(record))) => assert_eq!(record.code(), 8),
            other => panic!("expected the record of group 8, got {other:?}"),
        }
        assert!(p.next_tagged_message().is_none());
    }

    // -----------------------------------------------------------------
    // A line its group cannot use is not decoded
    // -----------------------------------------------------------------

    /// The sentences among the lines a discard record holds, as the
    /// bytes they were sent as.
    fn sentences_held(record: &DiscardedGroup) -> Vec<Vec<u8>> {
        record
            .lines()
            .filter_map(|line| match line {
                Line::Sentence(sentence) => Some(sentence.raw.to_vec()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_replaced_group_yields_none_of_its_messages_and_a_record_with_its_lines() {
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let cut_short = tagged_frame(&[b"g:1-2-7,s:old"], &position);
        // A group of one line on the same group code: complete at once.
        let whole = tagged_frame(&[b"g:1-1-7,s:new"], &position);

        for results in tagged_results_of_each_source(&[&cut_short, &whole]) {
            // The line's own result, then the record it caused.
            let [Ok(tagged), Err(AisError::GroupDiscarded(record))] = results.as_slice() else {
                panic!("expected a message and a record, got {results:?}");
            };
            assert_eq!(record.cause(), GroupDiscardCause::Replaced);
            assert_eq!(record.code(), 7);
            assert_eq!(sentences_held(record), core::slice::from_ref(&position));
            assert_eq!(tagged.tag_blocks().source(), Some(b"new".as_slice()));
        }
    }

    #[test]
    fn a_line_out_of_order_yields_its_error_then_the_record_of_its_group() {
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let first = tagged_frame(&[b"g:1-3-7,s:r1"], &position);
        let skipping = tagged_frame(&[b"g:3-3-7"], &position);

        for results in tagged_results_of_each_source(&[&first, &skipping]) {
            let [Err(AisError::Group(EnvelopeGroupError::LineOutOfOrder)), Err(AisError::GroupDiscarded(record))] =
                results.as_slice()
            else {
                panic!("expected an error and a record, got {results:?}");
            };
            assert_eq!(record.cause(), GroupDiscardCause::OutOfOrder);
            assert_eq!(sentences_held(record), core::slice::from_ref(&position));
        }
    }

    #[test]
    fn an_evicted_group_yields_a_record_and_the_group_that_took_its_slot_completes() {
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let mut p = AisFragmentParser::with_group_assembler(
            Streaming::new(),
            AisReassembler::new(),
            TagBlockGroupAssembler::with_limits(1, 16),
        );
        p.feed(&stream(&[
            &tagged_frame(&[b"g:1-2-7,s:old"], &position),
            &tagged_frame(&[b"g:1-2-8,s:new"], &position),
            &tag_block(b"g:2-2-8"),
        ]));

        match p.next_tagged_message() {
            Some(Err(AisError::GroupDiscarded(record))) => {
                assert_eq!(record.cause(), GroupDiscardCause::Evicted);
                assert_eq!(record.code(), 7);
                assert_eq!(sentences_held(&record), core::slice::from_ref(&position));
            }
            other => panic!("expected the record of the eviction, got {other:?}"),
        }
        let tagged = p.next_tagged_message().unwrap().unwrap();
        assert_eq!(tagged.tag_blocks().source(), Some(b"new".as_slice()));
        assert!(p.next_tagged_message().is_none());
    }

    #[test]
    fn tick_times_out_an_open_group_and_the_tagged_pull_yields_its_record() {
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let mut p = AisFragmentParser::with_group_assembler(
            Streaming::new(),
            AisReassembler::new(),
            TagBlockGroupAssembler::with_timeout_ms(16, 16, 10),
        );

        p.tick(0);
        p.feed(&stream(&[&tagged_frame(&[b"g:1-2-7,s:r1"], &position)]));
        assert!(p.next_tagged_message().is_none());
        assert_eq!(p.group_assembler().open_groups(), 1);
        assert_eq!(p.group_assembler().held_lines(), 1);

        p.tick(100);
        match p.next_tagged_message() {
            Some(Err(AisError::GroupDiscarded(record))) => {
                assert_eq!(record.cause(), GroupDiscardCause::TimedOut);
                assert_eq!(sentences_held(&record), core::slice::from_ref(&position));
            }
            other => panic!("expected the record of the timeout, got {other:?}"),
        }
        assert_eq!(p.group_assembler().open_groups(), 0);
        // The last line arrives too late: no group is open for it.
        p.feed(&stream(&[&tag_block(b"g:2-2-7")]));
        assert_eq!(
            p.next_tagged_message(),
            Some(Err(AisError::Group(EnvelopeGroupError::LineOutOfOrder)))
        );
        assert!(p.next_tagged_message().is_none());
    }

    #[test]
    fn a_line_whose_g_field_cannot_be_used_yields_an_error_and_is_not_decoded() {
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let unreadable = tagged_frame(&[b"g:x"], &position);
        let with_no_open_group = tagged_frame(&[b"g:2-2-7"], &position);
        let above_the_limit = tagged_frame(&[b"g:1-17-7"], &position);

        for results in tagged_results_of_each_source(&[&unreadable]) {
            assert_eq!(
                results,
                [Err(AisError::Group(EnvelopeGroupError::InvalidGrouping))]
            );
        }
        for results in tagged_results_of_each_source(&[&with_no_open_group]) {
            assert_eq!(
                results,
                [Err(AisError::Group(EnvelopeGroupError::LineOutOfOrder))]
            );
        }
        for results in tagged_results_of_each_source(&[&above_the_limit]) {
            // The variant is non-exhaustive, so this crate cannot build
            // one to compare with.
            assert!(
                matches!(
                    results.as_slice(),
                    [Err(AisError::Group(EnvelopeGroupError::TooManyLines {
                        total: 17,
                        max_lines: 16,
                        ..
                    }))]
                ),
                "{results:?}"
            );
        }
    }

    #[test]
    fn a_tick_surfaces_the_record_of_the_partial_then_of_the_group_then_the_next_line() {
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let mut p = AisFragmentParser::with_group_assembler(
            Streaming::new(),
            AisReassembler::with_timeout_ms(4, 10),
            TagBlockGroupAssembler::with_timeout_ms(16, 16, 10),
        );

        p.tick(0);
        p.feed(&stream(&[
            &tagged_frame(&[b"g:1-2-7"], &position),
            &build_aivdm(2, 1, Some(1), Some(b'B'), b"aa", 0),
        ]));
        assert!(p.next_tagged_message().is_none());

        p.tick(100);
        p.feed(&stream(&[&position]));
        assert!(matches!(
            p.next_tagged_message(),
            Some(Err(AisError::ReassemblyDiscarded(_)))
        ));
        assert!(matches!(
            p.next_tagged_message(),
            Some(Err(AisError::GroupDiscarded(_)))
        ));
        assert!(matches!(p.next_tagged_message(), Some(Ok(_))));
        assert!(p.next_tagged_message().is_none());
    }

    #[test]
    fn a_parser_built_without_a_group_assembler_has_the_default_one() {
        let by_new = AisFragmentParser::new(Streaming::new());
        let by_reassembler =
            AisFragmentParser::with_reassembler(Streaming::new(), AisReassembler::new());

        for p in [&by_new, &by_reassembler] {
            assert_eq!(
                p.group_assembler().max_open_groups(),
                DEFAULT_MAX_OPEN_GROUPS
            );
            assert_eq!(p.group_assembler().max_lines(), DEFAULT_MAX_GROUP_LINES);
            assert_eq!(p.group_assembler().timeout_ms(), None);
        }
    }

    #[test]
    fn next_message_decodes_every_sentence_and_ignores_g() {
        // A group that never completes: the tagged pull holds its
        // line, and `next_message` decodes it as sent.
        let position = build_aivdm(1, 1, None, Some(b'A'), TYPE1, 0);
        let first_of_two = tagged_frame(&[b"g:1-2-7,s:r1"], &position);
        let unreadable = tagged_frame(&[b"g:x"], &position);

        let mut plain = AisFragmentParser::new(Streaming::new());
        plain.feed(&stream(&[&first_of_two, &unreadable]));
        assert!(matches!(plain.next_message(), Some(Ok(_))));
        assert!(matches!(plain.next_message(), Some(Ok(_))));
        assert!(plain.next_message().is_none());
        assert_eq!(plain.group_assembler().held_lines(), 0);

        let mut tagged = AisFragmentParser::new(Streaming::new());
        tagged.feed(&stream(&[&first_of_two, &unreadable]));
        assert_eq!(
            tagged.next_tagged_message(),
            Some(Err(AisError::Group(EnvelopeGroupError::InvalidGrouping)))
        );
        assert!(tagged.next_tagged_message().is_none());
        assert_eq!(tagged.group_assembler().held_lines(), 1);
    }

    // -----------------------------------------------------------------
    // Explicit type annotations on the generic wrapper
    // -----------------------------------------------------------------

    #[test]
    fn generic_wrapper_works_with_one_shot() {
        let mut p: AisFragmentParser<OneShot> = AisFragmentParser::new(OneShot::new());
        p.feed(&build_aivdm(
            1,
            1,
            None,
            Some(b'A'),
            b"13aGmP0P00PD;88MD5MTDww@2<0L",
            0,
        ));
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type1(_)));
    }

    #[test]
    fn generic_wrapper_works_with_streaming() {
        let mut p: AisFragmentParser<Streaming> = AisFragmentParser::default();
        p.feed(&build_aivdm(
            1,
            1,
            None,
            Some(b'A'),
            b"13aGmP0P00PD;88MD5MTDww@2<0L",
            0,
        ));
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type1(_)));
    }

    // -----------------------------------------------------------------
    // Eviction: the discard record surfaces via next_message
    // -----------------------------------------------------------------

    #[test]
    fn streaming_surfaces_the_record_of_an_eviction() {
        // Small reassembler → easy to overflow in one test.
        let inner = Streaming::new();
        let reasm = AisReassembler::with_max_partials(2);
        let mut p = AisFragmentParser::with_reassembler(inner, reasm);

        // Three first fragments on different sequential ids: the third
        // evicts the oldest partial.
        let f1 = build_aivdm(2, 1, Some(1), Some(b'A'), b"aa", 0);
        let f2 = build_aivdm(2, 1, Some(2), Some(b'A'), b"bb", 0);
        let f3 = build_aivdm(2, 1, Some(3), Some(b'A'), b"cc", 0);
        let mut combined = Vec::new();
        for f in [&f1, &f2, &f3] {
            combined.extend_from_slice(f);
            combined.extend_from_slice(b"\r\n");
        }
        p.feed(&combined);

        // Every fragment is accepted, then the eviction's record
        // surfaces on the next poll.
        match p.next_message() {
            Some(Err(AisError::ReassemblyDiscarded(d))) => {
                assert_eq!(d.cause, DiscardCause::Evicted);
                assert_eq!(d.sequential_id, 1);
            }
            other => panic!("expected ReassemblyDiscarded, got {other:?}"),
        }
        assert!(p.next_message().is_none());
    }

    // -----------------------------------------------------------------
    // Clock: tick drives the timeout, next_message surfaces the record
    // -----------------------------------------------------------------

    #[test]
    fn tick_times_out_stale_partial_and_next_message_surfaces_it() {
        let inner = Streaming::new();
        let reasm = AisReassembler::with_timeout_ms(16, 1_000);
        let mut p = AisFragmentParser::with_reassembler(inner, reasm);

        // First fragment of a 2-fragment message at t=0.
        p.tick(0);
        p.feed(&build_aivdm(2, 1, Some(1), Some(b'A'), b"aa", 0));
        p.feed(b"\r\n");
        assert!(p.next_message().is_none());
        assert_eq!(p.reassembler().held_partials(), 1);

        // Time jumps past the age limit without fragment 2 arriving:
        // the tick discards the partial, the next poll returns the
        // queued record.
        p.tick(5_000);
        assert_eq!(p.reassembler().held_partials(), 0);
        match p.next_message() {
            Some(Err(AisError::ReassemblyDiscarded(d))) => {
                assert_eq!(d.cause, DiscardCause::TimedOut);
                assert_eq!(d.fragments, 1);
            }
            other => panic!("expected ReassemblyDiscarded, got {other:?}"),
        }
        assert!(p.next_message().is_none());
    }

    #[test]
    fn tick_within_timeout_keeps_partial() {
        let inner = Streaming::new();
        let reasm = AisReassembler::with_timeout_ms(16, 10_000);
        let mut p = AisFragmentParser::with_reassembler(inner, reasm);

        // Two-fragment message that arrives slowly but within the
        // timeout window.
        p.tick(0);
        p.feed(&build_aivdm(2, 1, Some(2), Some(b'A'), TYPE5_FRAG_A, 0));
        p.feed(b"\r\n");
        assert!(p.next_message().is_none());

        // Time advanced 5s — still under the 10s age limit.
        p.tick(5_000);
        p.feed(&build_aivdm(2, 2, Some(2), Some(b'A'), TYPE5_FRAG_B, 2));
        p.feed(b"\r\n");
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type5(_)));
    }

    #[test]
    fn tick_through_envelope_parser_enum_times_out_stale_partial() {
        let reasm = AisReassembler::with_timeout_ms(16, 1_000);
        let mut p =
            AisFragmentParser::with_reassembler(marlin_nmea_envelope::Parser::streaming(), reasm);
        p.tick(0);
        p.feed(&build_aivdm(2, 1, Some(1), Some(b'A'), b"aa", 0));
        p.feed(b"\r\n");
        assert!(p.next_message().is_none());
        p.tick(5_000);
        match p.next_message() {
            Some(Err(AisError::ReassemblyDiscarded(d))) => {
                assert_eq!(d.cause, DiscardCause::TimedOut);
            }
            other => panic!("expected ReassemblyDiscarded, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Source mode chosen at runtime: wrap the envelope `Parser` enum
    // -----------------------------------------------------------------

    #[test]
    fn wraps_envelope_parser_enum_for_runtime_source_mode() {
        let use_streaming = true;
        let source = if use_streaming {
            marlin_nmea_envelope::Parser::streaming()
        } else {
            marlin_nmea_envelope::Parser::one_shot()
        };
        let reasm = AisReassembler::with_timeout_ms(4, 1_000);
        let mut p = AisFragmentParser::with_reassembler(source, reasm);
        p.tick(0);
        p.feed(&build_aivdm(
            1,
            1,
            None,
            Some(b'A'),
            b"13aGmP0P00PD;88MD5MTDww@2<0L",
            0,
        ));
        let msg = p.next_message().unwrap().unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type1(_)));
        assert_eq!(p.reassembler().held_partials(), 0);
    }
}
