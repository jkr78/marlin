//! AIS parser wrapper — typed `feed` / `next_message` over any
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
//! 4. [`decode_message`](crate::decode_message) to turn the armored
//!    payload into a typed [`AisMessage`].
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
//! from a [`LineSource`], which the envelope's sources are.

use alloc::vec::Vec;

use marlin_nmea_envelope::{Line, LineSource, RawSentence, SentenceSource, TagBlocks};

use crate::{
    armor, decode_message, parse_aivdm_wrapper, AisError, AisMessage, AisReassembler,
    ReassembledPayload,
};

// ---------------------------------------------------------------------------
// Generic wrapper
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
/// `c:`: it yields the message as a [`TaggedAisMessage`]. A parser is
/// driven by one of the two pulls.
#[derive(Debug)]
pub struct AisFragmentParser<P> {
    inner: P,
    reassembler: AisReassembler,
}

impl<P> AisFragmentParser<P> {
    /// Wrap `inner` with a default-sized reassembler
    /// ([`crate::DEFAULT_MAX_PARTIALS`] slots).
    #[must_use]
    pub fn new(inner: P) -> Self {
        Self {
            inner,
            reassembler: AisReassembler::new(),
        }
    }

    /// Wrap `inner` with a caller-supplied reassembler. Use this to
    /// pick a non-default `max_partials`.
    #[must_use]
    pub fn with_reassembler(inner: P, reassembler: AisReassembler) -> Self {
        Self { inner, reassembler }
    }

    /// Borrow the underlying envelope parser.
    #[must_use]
    pub fn inner(&self) -> &P {
        &self.inner
    }

    /// Mutably borrow the underlying envelope parser.
    pub fn inner_mut(&mut self) -> &mut P {
        &mut self.inner
    }

    /// Borrow the reassembler — useful for diagnostics
    /// ([`AisReassembler::held_partials`](crate::AisReassembler::held_partials)).
    #[must_use]
    pub fn reassembler(&self) -> &AisReassembler {
        &self.reassembler
    }

    /// Advance the reassembler's clock to `now_ms`, discarding partials
    /// past the age limit. Each timeout surfaces as
    /// `Err(AisError::ReassemblyDiscarded(_))` from the following calls
    /// of [`next_message`](Self::next_message) or
    /// [`next_tagged_message`](Self::next_tagged_message), and fragments
    /// pulled after this call are stamped with `now_ms`.
    ///
    /// Only meaningful with an
    /// [`AisReassembler::with_timeout_ms`](crate::AisReassembler::with_timeout_ms)
    /// reassembler. `now_ms` is a monotonic millisecond timestamp
    /// chosen by the caller (e.g.
    /// `Instant::now().duration_since(epoch).as_millis()`
    /// in std, or a platform tick counter in embedded); the crate never
    /// reads a clock itself (ADR-0004).
    pub fn tick(&mut self, now_ms: u64) {
        self.reassembler.tick(now_ms);
    }

    /// Unwrap back to the underlying envelope parser. The reassembler
    /// and any partials it holds are dropped, with no discard record.
    #[must_use]
    pub fn into_inner(self) -> P {
        self.inner
    }
}

impl<P: SentenceSource> AisFragmentParser<P> {
    /// Push raw bytes into the underlying envelope parser.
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
    ///   (checksum, framing). The underlying parser has advanced past
    ///   the bad bytes.
    /// - `Some(Err(AisError::NotAnAisSentence))` — a non-AIS sentence
    ///   (e.g. `$GPGGA`) leaked through the envelope parser. Callers
    ///   that mix AIS and NMEA on the same channel should run a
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
    ///   payload length).
    /// - `None` — nothing to yield until more bytes are fed or a
    ///   [`tick`](Self::tick) times a partial out; call
    ///   [`feed`](Self::feed).
    ///
    /// The message comes with no TAG block:
    /// [`next_tagged_message`](Self::next_tagged_message) yields it
    /// with those of its lines. Drive a parser with one of the two
    /// pulls. Mixing them on one parser is not supported.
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
                Ok(Some(assembled)) => return Some(finish_assembled(&assembled)),
                Ok(None) => {}
                Err(e) => return Some(Err(e)),
            }
        }
    }
}

impl<P: LineSource> AisFragmentParser<P> {
    /// Pull the next complete AIS message as a tagged message: with the
    /// TAG blocks of the lines that carried it.
    ///
    /// The message is the one [`next_message`](Self::next_message)
    /// yields for the same bytes, and the errors are its errors, in its
    /// order. Beside it come the TAG block runs of its fragments: see
    /// [`TaggedAisMessage::tag_blocks`].
    ///
    /// This pull reads lines, where
    /// [`next_message`](Self::next_message) reads sentences. A lone TAG
    /// block run is a line with no sentence: it yields nothing, and its
    /// TAG blocks join no message. A `g:` field changes nothing: a line
    /// of a TAG block group is taken as any other line.
    ///
    /// Drive a parser with one of the two pulls. Mixing them on one
    /// parser is not supported.
    pub fn next_tagged_message(&mut self) -> Option<Result<TaggedAisMessage, AisError>> {
        loop {
            // Queued discard records: see `next_message`.
            if let Some(err) = self.reassembler.take_pending_error() {
                return Some(Err(err));
            }
            let line = match self.inner.next_line()? {
                Ok(line) => line,
                Err(e) => return Some(Err(AisError::from(e))),
            };
            // A lone TAG block run holds no sentence to decode.
            let Line::Sentence(raw) = line else {
                continue;
            };
            match feed_sentence(&mut self.reassembler, &raw) {
                Ok(Some(assembled)) => return Some(finish_tagged(assembled)),
                Ok(None) => {}
                Err(e) => return Some(Err(e)),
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
    /// The TAG blocks of the lines that carried the message: the TAG
    /// block run of each of its fragments, read as one run. Empty when
    /// no fragment had a TAG block.
    ///
    /// The run and its readers are those of
    /// [`ReassembledPayload::tag_blocks`], which says in what order the
    /// TAG blocks stand and what `source()` and `unix_time()` read from
    /// a message of several fragments.
    #[must_use]
    pub fn tag_blocks(&self) -> TagBlocks<'_> {
        // The bytes are those `ReassembledPayload::tag_blocks` reads,
        // and its parse cannot fail.
        TagBlocks::parse(&self.tag_blocks).unwrap_or_default()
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

/// Decode a reassembled armored payload into a typed [`AisMessage`].
///
/// Takes only concrete types (no HRTB), so `next_message` can call it:
/// rustc rejects a `for<'a> SentenceSource<Item<'a> = RawSentence<'a>>`-
/// bounded method that calls another function sharing the bound
/// ("P does not live long enough").
fn finish_assembled(assembled: &ReassembledPayload) -> Result<AisMessage, AisError> {
    let (bits, total_bits) = armor::decode(&assembled.payload, assembled.fill_bits)?;
    decode_message(&bits, total_bits, assembled.is_own_ship)
}

/// Decode a reassembled armored payload into a [`TaggedAisMessage`],
/// which takes over its TAG blocks.
fn finish_tagged(assembled: ReassembledPayload) -> Result<TaggedAisMessage, AisError> {
    let message = finish_assembled(&assembled)?;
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
    use marlin_nmea_envelope::{EnvelopeError, OneShot, Parser, Streaming};

    use super::*;
    use crate::{
        testing::{armor_encode, build_aivdm, tag_block, BitWriter},
        AisMessageBody, DiscardCause,
    };
    use alloc::vec::Vec;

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
