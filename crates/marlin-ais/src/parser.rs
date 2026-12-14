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

use marlin_nmea_envelope::{RawSentence, SentenceSource};

use crate::{
    armor, decode_message_with, parse_aivdm_wrapper, AisDecodeOptions, AisError, AisMessage,
    AisReassembler, ReassembledPayload,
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
/// reassembled transparently. A sentence with a valid TAG block
/// group (`g:part-total-id`) is joined by that group, so two stations on
/// one feed can reuse a sequential id. The decoded [`AisMessage`] holds
/// the TAG block of its first sentence. Each
/// [`next_message`](Self::next_message) call either yields a complete
/// [`AisMessage`], an error, or `None` (no complete message available
/// yet).
///
/// Every constructor starts with the default [`AisDecodeOptions`];
/// [`with_options`](Self::with_options) and
/// [`set_options`](Self::set_options) choose others.
#[derive(Debug)]
pub struct AisFragmentParser<P> {
    inner: P,
    reassembler: AisReassembler,
    options: AisDecodeOptions,
}

impl<P> AisFragmentParser<P> {
    /// Wrap `inner` with a default-sized reassembler
    /// ([`crate::DEFAULT_MAX_PARTIALS`] slots).
    #[must_use]
    pub fn new(inner: P) -> Self {
        Self::with_reassembler(inner, AisReassembler::new())
    }

    /// Wrap `inner` with a caller-supplied reassembler. Use this to
    /// pick a non-default `max_partials`.
    #[must_use]
    pub fn with_reassembler(inner: P, reassembler: AisReassembler) -> Self {
        Self {
            inner,
            reassembler,
            options: AisDecodeOptions::default(),
        }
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
    /// `Err(AisError::ReassemblyDiscarded(_))` from the following
    /// [`next_message`](Self::next_message) calls, and fragments pulled
    /// after this call are stamped with `now_ms`.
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

impl<P> AisFragmentParser<P>
where
    P: for<'a> SentenceSource<Item<'a> = RawSentence<'a>>,
{
    /// Push raw bytes into the underlying envelope parser.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.inner.feed(bytes);
    }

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
    ///   a payload length the parser's [`AisDecodeOptions`] reject).
    /// - `None` — nothing to yield until more bytes are fed or a
    ///   [`tick`](Self::tick) times a partial out; call
    ///   [`feed`](Self::feed).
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
            let header = match parse_aivdm_wrapper(&raw) {
                Ok(h) => h,
                Err(e) => return Some(Err(e)),
            };
            match self.reassembler.feed_fragment(&header) {
                Ok(Some(assembled)) => return Some(finish_assembled(&assembled, &self.options)),
                Ok(None) => {}
                Err(e) => return Some(Err(e)),
            }
        }
    }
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

impl<P: Default> Default for AisFragmentParser<P> {
    fn default() -> Self {
        Self::new(P::default())
    }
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
    use marlin_nmea_envelope::{EnvelopeError, OneShot, Streaming};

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
