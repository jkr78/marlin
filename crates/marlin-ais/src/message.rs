//! Top-level AIS message enum and dispatcher.
//!
//! Two entry points, layered, each with a `_with` form that takes the
//! caller's [`AisDecodeOptions`]:
//!
//! - [`decode_message`] — bit-level primitive. Takes an already-armored
//!   bit buffer (as produced by [`crate::armor::decode`] or by an
//!   eventual multi-sentence reassembler), peeks the 6-bit `msg_type`
//!   field and the 2-bit repeat indicator, and routes to the body
//!   decoder of that message type. The `is_own_ship` flag is envelope
//!   metadata the caller supplies from the
//!   [`AivdmHeader`](crate::AivdmHeader).
//!
//! - [`decode`] — single-fragment convenience over a [`RawSentence`].
//!   Runs the full `parse_aivdm_wrapper → armor::decode → decode_message`
//!   pipeline in one call. Intended for callers that know their input
//!   is single-fragment (`fragment_count == 1`); multi-fragment inputs
//!   will typically produce [`AisError::PayloadBelowFloor`] because the
//!   partial payload is too short for its declared type. Multi-sentence
//!   reassembly is the job of [`AisFragmentParser`](crate::AisFragmentParser).
//!
//! The dispatcher applies the payload length policy for every typed
//! message type in one place: it checks the payload against the type's
//! layout, pads a short payload when the policy allows, and records the
//! outcome in [`AisMessage::corrections`] (ADR-0035).

use alloc::vec::Vec;

use marlin_nmea_envelope::RawSentence;

use crate::layout::{saturate_u16, Layout, Padded};
use crate::shared_types::MSG_TYPE_BITS;
use crate::{
    armor, decode_aid_to_navigation_report, decode_base_station_report,
    decode_extended_position_report_b, decode_long_range_position_report, decode_position_report_a,
    decode_position_report_b, decode_sar_aircraft_position_report, decode_static_and_voyage_a,
    decode_static_data_b, parse_aivdm_wrapper, AidToNavigationReport, AisCorrection,
    AisDecodeOptions, AisError, BaseStationReport, BitReader, ExtendedPositionReportB,
    LongRangePositionReport, PositionReportA, PositionReportB, SarAircraftPositionReport,
    StaticAndVoyageA, StaticDataB, StaticDataB24A, StaticDataB24B,
};

/// Width of the repeat indicator, which follows `msg_type`.
const REPEAT_INDICATOR_BITS: usize = 2;

/// A fully decoded AIS message: what every message carries, plus the
/// body of its type.
///
/// `is_own_ship` (the `!AIVDM` vs `!AIVDO` distinction from the
/// envelope) and `repeat_indicator` (bits 6-7 of the payload) hold for
/// every message type; `body` holds what is specific to one. The
/// repeat indicator sits here and not on each body struct so that
/// [`AisMessageBody::Other`], which has no body struct, carries it too.
///
/// `#[non_exhaustive]` so another field common to every message
/// (channel, fragment count) can be added in a minor version.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct AisMessage {
    /// `true` if the source sentence was `!AIVDO` (own-ship loopback),
    /// `false` if `!AIVDM` (received from another vessel). The AIS
    /// binary payload layout is identical in both cases; only the
    /// envelope tag differs.
    pub is_own_ship: bool,
    /// How many times a repeater station has relayed the message, 0 to
    /// 3. 3 also tells repeaters not to relay it again.
    pub repeat_indicator: u8,
    /// The decoded message body.
    pub body: AisMessageBody,
    /// What the decoder changed about the payload length so the layout
    /// fits: empty when the payload decoded as received. Filled under
    /// every [`AisDecodeOptions`], the default included, so a long
    /// payload accepted with its trailing bits ignored is visible. An
    /// empty `Vec` does not allocate. [`AisMessageBody::Other`] has no
    /// layout and carries no correction.
    pub corrections: Vec<AisCorrection>,
}

/// The decoded AIS payload, dispatched on the 6-bit `msg_type` field.
///
/// `#[non_exhaustive]` so additional message types can be added as typed
/// variants in minor versions without a breaking change. Types this crate
/// does not yet decode are surfaced as [`Self::Other`] with the raw bit
/// buffer preserved.
///
/// The decoded types are listed on each variant below and in the crate
/// README's message-type table.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum AisMessageBody {
    /// Type 1 — Class A scheduled position report.
    Type1(PositionReportA),
    /// Type 2 — Class A assigned scheduled position report.
    Type2(PositionReportA),
    /// Type 3 — Class A special position report (interrogation response).
    Type3(PositionReportA),
    /// Type 4 — base station report.
    Type4(BaseStationReport),
    /// Type 5 — Class A static and voyage data.
    Type5(StaticAndVoyageA),
    /// Type 9 — standard SAR aircraft position report.
    Type9(SarAircraftPositionReport),
    /// Type 18 — Class B CS position report.
    Type18(PositionReportB),
    /// Type 19 — Class B extended position report (Type 18 plus the
    /// Class A static tail: vessel name, ship type, dimensions, EPFD).
    Type19(ExtendedPositionReportB),
    /// Type 11 — UTC/date response of a mobile station, with the Type 4
    /// layout.
    Type11(BaseStationReport),
    /// Type 21 — aid-to-navigation report (variable length: 272 bits
    /// plus an optional name extension).
    Type21(AidToNavigationReport),
    /// Type 24 Part A — Class B static, vessel name.
    Type24A(StaticDataB24A),
    /// Type 24 Part B — Class B static, ship type + call sign + extent
    /// (dimensions or mother-ship MMSI) + EPFD type.
    Type24B(StaticDataB24B),
    /// Type 27 — AIS satellite (long-range) position report.
    Type27(LongRangePositionReport),
    /// Any message type this crate does not yet decode. The raw bit
    /// buffer is preserved so callers can plug in their own decoder or
    /// log the payload for later inspection.
    ///
    /// `#[non_exhaustive]` so that it can gain a field in a minor
    /// version: a pattern on it ends in `..`.
    #[non_exhaustive]
    Other {
        /// 6-bit message-type field from the start of the payload.
        msg_type: u8,
        /// The unconsumed bit buffer (caller owns, may pass to a
        /// custom [`BitReader`]).
        raw_payload: Vec<u8>,
        /// Number of valid bits in `raw_payload` (may be less than
        /// `raw_payload.len() * 8` when fill bits were applied).
        total_bits: usize,
    },
}

/// Bit-level AIS message dispatcher with the default
/// [`AisDecodeOptions`].
///
/// Equivalent to `decode_message_with(bits, total_bits, is_own_ship,
/// &AisDecodeOptions::default())`: a payload below its type's floor
/// fails, and a payload above its ceiling decodes with the trailing bits
/// ignored and an [`AisCorrection::IgnoredTrailing`] on the message.
///
/// # Errors
///
/// As [`decode_message_with`].
pub fn decode_message(
    bits: &[u8],
    total_bits: usize,
    is_own_ship: bool,
) -> Result<AisMessage, AisError> {
    decode_message_with(bits, total_bits, is_own_ship, &AisDecodeOptions::default())
}

/// Bit-level AIS message dispatcher.
///
/// Peeks the 6-bit `msg_type` and the 2-bit repeat indicator at the
/// head of `bits`, checks the payload
/// length against the type's layout under `options`, routes to the
/// per-type decoder, and wraps the result in [`AisMessage`] with the
/// repeat indicator, the caller-provided `is_own_ship` flag and the
/// corrections the length policy made.
///
/// A short payload that [`ShortPayload::Pad`](crate::ShortPayload::Pad)
/// admits is copied into a zero-padded stack buffer of the type's floor
/// length; the decode does not allocate for it.
///
/// Each body decoder starts again at the first bit: it compares the
/// message type with its own and skips that prefix; the peek here does
/// not advance a shared cursor. The dispatcher picks the decoder
/// by the same number, so it never returns
/// [`AisError::WrongMessageType`] or [`AisError::WrongPartNumber`].
///
/// # Errors
///
/// - [`AisError::PayloadTooShort`] if `total_bits < 8` (can't read
///   `msg_type` and the repeat indicator).
/// - [`AisError::PayloadBelowFloor`] if the payload is below the type's
///   floor and the short policy does not pad it.
/// - [`AisError::PayloadAboveCeiling`] if the payload is above the
///   type's ceiling under [`LongPayload::Reject`](crate::LongPayload::Reject).
pub fn decode_message_with(
    bits: &[u8],
    total_bits: usize,
    is_own_ship: bool,
    options: &AisDecodeOptions,
) -> Result<AisMessage, AisError> {
    if total_bits < MSG_TYPE_BITS + REPEAT_INDICATOR_BITS {
        return Err(AisError::PayloadTooShort);
    }
    // Use BitReader to honour the saturating-zero contract even on
    // pathological inputs (empty slice with total_bits >= 8). The
    // reader's own bounds check prevents out-of-bounds indexing.
    let mut prefix = BitReader::new(bits, total_bits);
    let msg_type = (prefix.u(MSG_TYPE_BITS) & 0x3F) as u8;
    let repeat_indicator = (prefix.u(REPEAT_INDICATOR_BITS) & 0b11) as u8;

    let layout = if msg_type == TYPE_24 {
        // No part can decode a payload below Part A's floor, so it fails
        // before the part number is read. Past that check total_bits is
        // at least 40, so the part number is the low two bits of byte 4
        // (bits 38 and 39).
        Layout::TYPE_24.fit_floor(msg_type, total_bits, options)?;
        Layout::of_type_24_part(bits.get(4).map_or(0, |byte| u64::from(byte & 0x03)))
    } else {
        Layout::of(msg_type)
    };
    let Some(layout) = layout else {
        return Ok(message(
            is_own_ship,
            repeat_indicator,
            other_payload(msg_type, bits, total_bits),
            Vec::new(),
        ));
    };

    let corrections = match layout.fit(msg_type, total_bits, options)? {
        None => Vec::new(),
        Some(AisCorrection::PaddedShort { floor_bits, .. }) => {
            return decode_padded(
                msg_type,
                repeat_indicator,
                bits,
                total_bits,
                floor_bits,
                is_own_ship,
            );
        }
        Some(correction) => alloc::vec![correction],
    };
    let body = decode_body(msg_type, bits, total_bits)?;
    Ok(message(is_own_ship, repeat_indicator, body, corrections))
}

/// Decode a short payload from a zero-padded copy of `floor_bits` bits.
///
/// Out of line and cold, so the stack buffer and the second decode call
/// stay out of the common path of [`decode_message_with`].
#[cold]
#[inline(never)]
fn decode_padded(
    msg_type: u8,
    repeat_indicator: u8,
    bits: &[u8],
    total_bits: usize,
    floor_bits: usize,
    is_own_ship: bool,
) -> Result<AisMessage, AisError> {
    let padded = Padded::new(bits, total_bits, floor_bits).ok_or(AisError::PayloadBelowFloor {
        msg_type,
        floor_bits: saturate_u16(floor_bits),
        total_bits: saturate_u16(total_bits),
    })?;
    let body = decode_body(msg_type, padded.bits(), floor_bits)?;
    let correction = AisCorrection::PaddedShort {
        floor_bits,
        total_bits,
    };
    Ok(message(
        is_own_ship,
        repeat_indicator,
        body,
        alloc::vec![correction],
    ))
}

/// Decode a single-fragment AIS sentence end-to-end with the default
/// [`AisDecodeOptions`].
///
/// Equivalent to `decode_with(raw, &AisDecodeOptions::default())`.
///
/// # Errors
///
/// As [`decode_with`].
pub fn decode(raw: &RawSentence<'_>) -> Result<AisMessage, AisError> {
    decode_with(raw, &AisDecodeOptions::default())
}

/// Decode a single-fragment AIS sentence end-to-end.
///
/// Runs the full pipeline: envelope wrapper parse → armor decode →
/// [`decode_message_with`]. Intended for `fragment_count == 1` inputs.
/// Multi-fragment inputs are not rejected explicitly — their partial
/// payload usually decodes to [`AisError::PayloadBelowFloor`] because
/// each body decoder has a floor. Use
/// [`AisFragmentParser`](crate::AisFragmentParser) to handle
/// multi-fragment messages correctly.
///
/// # Errors
///
/// - [`AisError::NotAnAisSentence`] if `raw` is not `!VDM`/`!VDO`.
/// - [`AisError::MalformedWrapper`] on a structurally bad AIVDM header.
/// - [`AisError::InvalidArmorChar`] / [`AisError::InvalidFillBits`] /
///   [`AisError::PayloadTooShort`] / [`AisError::PayloadTooLong`] from
///   [`armor::decode`].
/// - Any error from [`decode_message_with`].
pub fn decode_with(
    raw: &RawSentence<'_>,
    options: &AisDecodeOptions,
) -> Result<AisMessage, AisError> {
    let header = parse_aivdm_wrapper(raw)?;
    let (bits, total_bits) = armor::decode(header.payload, header.fill_bits)?;
    decode_message_with(&bits, total_bits, header.is_own_ship, options)
}

/// The Type 24 message type, whose layout depends on its part number.
const TYPE_24: u8 = 24;

/// Route a payload the length policy admitted to its per-type decoder.
fn decode_body(msg_type: u8, bits: &[u8], total_bits: usize) -> Result<AisMessageBody, AisError> {
    Ok(match msg_type {
        1 => AisMessageBody::Type1(decode_position_report_a(bits, total_bits)?),
        2 => AisMessageBody::Type2(decode_position_report_a(bits, total_bits)?),
        3 => AisMessageBody::Type3(decode_position_report_a(bits, total_bits)?),
        4 => AisMessageBody::Type4(decode_base_station_report(bits, total_bits)?),
        11 => AisMessageBody::Type11(decode_base_station_report(bits, total_bits)?),
        5 => AisMessageBody::Type5(decode_static_and_voyage_a(bits, total_bits)?),
        9 => AisMessageBody::Type9(decode_sar_aircraft_position_report(bits, total_bits)?),
        18 => AisMessageBody::Type18(decode_position_report_b(bits, total_bits)?),
        19 => AisMessageBody::Type19(decode_extended_position_report_b(bits, total_bits)?),
        21 => AisMessageBody::Type21(decode_aid_to_navigation_report(bits, total_bits)?),
        TYPE_24 => match decode_static_data_b(bits, total_bits)? {
            StaticDataB::PartA(a) => AisMessageBody::Type24A(a),
            StaticDataB::PartB(b) => AisMessageBody::Type24B(b),
            StaticDataB::Reserved { .. } => other_payload(msg_type, bits, total_bits),
        },
        27 => AisMessageBody::Type27(decode_long_range_position_report(bits, total_bits)?),
        _ => other_payload(msg_type, bits, total_bits),
    })
}

fn message(
    is_own_ship: bool,
    repeat_indicator: u8,
    body: AisMessageBody,
    corrections: Vec<AisCorrection>,
) -> AisMessage {
    AisMessage {
        is_own_ship,
        repeat_indicator,
        body,
        corrections,
    }
}

/// Build an `Other` variant by copying the bit buffer out. Factored
/// so the "unknown" and "reserved Type 24 part" paths share a body.
fn other_payload(msg_type: u8, bits: &[u8], total_bits: usize) -> AisMessageBody {
    AisMessageBody::Other {
        msg_type,
        raw_payload: bits.to_vec(),
        total_bits,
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
    use super::*;
    use crate::testing::{build_aivdm, parse_raw, BitWriter};

    // -----------------------------------------------------------------
    // Helpers: synthetic payloads for dispatcher tests
    // -----------------------------------------------------------------

    /// Build a minimal 168-bit Type 1/2/3 payload with a caller-chosen
    /// `msg_type`. MMSI is the only interesting field; all others are
    /// zero or sentinel.
    fn build_class_a_position_report(msg_type: u8, mmsi: u32) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, u64::from(msg_type));
        w.u(2, 0); // repeat indicator
        w.u(30, u64::from(mmsi));
        w.u(4, 0); // nav status
        w.i(8, -128); // rot sentinel
        w.u(10, 1023); // sog sentinel
        w.b(false);
        w.i(28, 0); // lon
        w.i(27, 0); // lat
        w.u(12, 3600); // cog sentinel
        w.u(9, 511); // heading sentinel
        w.u(6, 60); // timestamp N/A
        w.u(2, 0);
        w.u(3, 0);
        w.b(false);
        w.u(19, 0);
        w.finish()
    }

    fn build_type5(mmsi: u32) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 5); // msg_type
        w.u(2, 0); // repeat indicator
        w.u(30, u64::from(mmsi));
        // Pad remaining 386 bits with zeros. BitWriter tops out at u(64,..)
        // per call, so split into chunks.
        for _ in 0..6 {
            w.u(64, 0);
        }
        w.u(2, 0);
        w.finish()
    }

    fn build_type18(mmsi: u32) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 18);
        w.u(2, 0);
        w.u(30, u64::from(mmsi));
        w.u(8, 0); // reserved
        w.u(10, 1023); // sog sentinel
        w.b(false);
        w.i(28, 0);
        w.i(27, 0);
        w.u(12, 3600);
        w.u(9, 511);
        w.u(6, 60);
        w.u(2, 0);
        for _ in 0..7 {
            w.b(false);
        }
        w.u(20, 0);
        w.finish()
    }

    fn build_type24_part_a(mmsi: u32) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 24);
        w.u(2, 0);
        w.u(30, u64::from(mmsi));
        w.u(2, 0); // part A
                   // 20 6-bit @-chars = 120 bits of name.
        for _ in 0..15 {
            w.u(8, 0);
        }
        // Header (40) + name (120) = 160 bits per ITU-R M.1371-6 §A7-3.22, Table 76.
        w.finish()
    }

    fn build_type24_part_b(mmsi: u32) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 24);
        w.u(2, 0);
        w.u(30, u64::from(mmsi));
        w.u(2, 1); // part B
        w.u(8, 0); // ship type
                   // 7+7 6-bit chars = 84 bits; then 30 dim bits; then 6 spare.
        for _ in 0..15 {
            w.u(8, 0);
        }
        w.finish()
    }

    /// Build an arbitrary-msg-type 168-bit payload (used for unknown /
    /// Type 19 routing tests).
    fn build_unknown(msg_type: u8) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, u64::from(msg_type));
        w.u(2, 0);
        // Pad to 168 bits total (160 more).
        for _ in 0..2 {
            w.u(64, 0);
        }
        w.u(32, 0);
        w.finish()
    }

    /// Build a `total_bits` payload with only `msg_type` and `mmsi` set;
    /// every other bit is zero. Enough for routing tests, which only
    /// check which variant a type lands in.
    fn build_min_payload(
        msg_type: u8,
        mmsi: u32,
        total_bits: usize,
    ) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, u64::from(msg_type));
        w.u(2, 0); // repeat indicator
        w.u(30, u64::from(mmsi));
        let mut remaining = total_bits - 38;
        while remaining > 0 {
            let n = remaining.min(64);
            w.u(n, 0);
            remaining -= n;
        }
        w.finish()
    }

    // -----------------------------------------------------------------
    // Dispatcher routes each known type to the right variant
    // -----------------------------------------------------------------

    #[test]
    fn routes_type_1_to_type1_variant() {
        let (bits, total) = build_class_a_position_report(1, 111);
        let msg = decode_message(&bits, total, false).unwrap();
        assert!(!msg.is_own_ship);
        match msg.body {
            AisMessageBody::Type1(pra) => assert_eq!(pra.mmsi, 111),
            other => panic!("expected Type1, got {other:?}"),
        }
    }

    #[test]
    fn routes_type_2_to_type2_variant() {
        let (bits, total) = build_class_a_position_report(2, 222);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type2(pra) => assert_eq!(pra.mmsi, 222),
            other => panic!("expected Type2, got {other:?}"),
        }
    }

    #[test]
    fn routes_type_3_to_type3_variant() {
        let (bits, total) = build_class_a_position_report(3, 333);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type3(pra) => assert_eq!(pra.mmsi, 333),
            other => panic!("expected Type3, got {other:?}"),
        }
    }

    #[test]
    fn routes_type_5_to_type5_variant() {
        let (bits, total) = build_type5(555);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type5(sva) => assert_eq!(sva.mmsi, 555),
            other => panic!("expected Type5, got {other:?}"),
        }
    }

    #[test]
    fn routes_type_18_to_type18_variant() {
        let (bits, total) = build_type18(18_000);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type18(prb) => assert_eq!(prb.mmsi, 18_000),
            other => panic!("expected Type18, got {other:?}"),
        }
    }

    #[test]
    fn routes_type_24_part_a_to_type24a_variant() {
        let (bits, total) = build_type24_part_a(24_001);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type24A(a) => assert_eq!(a.mmsi, 24_001),
            other => panic!("expected Type24A, got {other:?}"),
        }
    }

    #[test]
    fn routes_type_24_part_b_to_type24b_variant() {
        let (bits, total) = build_type24_part_b(24_002);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type24B(b) => assert_eq!(b.mmsi, 24_002),
            other => panic!("expected Type24B, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Type 9 routes to its typed variant
    // -----------------------------------------------------------------

    #[test]
    fn routes_type_9_to_type9_variant() {
        // 168 bits with just msg_type + mmsi set; everything else zero.
        let mut w = BitWriter::new();
        w.u(6, 9);
        w.u(2, 0);
        w.u(30, 111_000_009);
        // Pad remaining 130 bits.
        w.u(64, 0);
        w.u(64, 0);
        w.u(2, 0);
        let (bits, total) = w.finish();
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type9(sar) => assert_eq!(sar.mmsi, 111_000_009),
            other => panic!("expected Type9, got {other:?}"),
        }
    }

    #[test]
    fn routes_type_27_to_type27_variant() {
        let mut w = BitWriter::new();
        w.u(6, 27);
        w.u(2, 0);
        w.u(30, 111_000_027);
        w.u(58, 0);
        let (bits, total) = w.finish();
        assert_eq!(total, 96);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type27(lr) => assert_eq!(lr.mmsi, 111_000_027),
            other => panic!("expected Type27, got {other:?}"),
        }
    }

    #[test]
    fn type_27_short_payload_is_rejected() {
        let (bits, _) = build_unknown(27);
        assert_eq!(
            decode_message(&bits, 95, false),
            Err(below_floor(27, 96, 95))
        );
    }

    #[test]
    fn type_9_short_payload_is_rejected() {
        let (bits, _) = build_unknown(9);
        assert_eq!(
            decode_message(&bits, 167, false),
            Err(below_floor(9, 168, 167))
        );
    }

    // -----------------------------------------------------------------
    // Type 19 routes to its typed variant
    // -----------------------------------------------------------------

    #[test]
    fn routes_type_19_to_type19_variant() {
        // Minimum 312-bit payload with just msg_type + mmsi set.
        let mut w = BitWriter::new();
        w.u(6, 19);
        w.u(2, 0);
        w.u(30, 19_000);
        // Pad remaining 274 bits.
        for _ in 0..4 {
            w.u(64, 0);
        }
        w.u(18, 0);
        let (bits, total) = w.finish();
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type19(eprb) => assert_eq!(eprb.mmsi, 19_000),
            other => panic!("expected Type19, got {other:?}"),
        }
    }

    #[test]
    fn type_19_short_payload_is_rejected() {
        // 168 bits is enough for Type 18 but not Type 19 (needs 312).
        let (bits, total) = build_unknown(19);
        assert_eq!(
            decode_message(&bits, total, false),
            Err(below_floor(19, 312, 168))
        );
    }

    // -----------------------------------------------------------------
    // Type 21 routes to its typed variant
    // -----------------------------------------------------------------

    #[test]
    fn routes_type_21_to_type21_variant() {
        let (bits, total) = build_min_payload(21, 992_000_021, 272);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Type21(aton) => assert_eq!(aton.mmsi, 992_000_021),
            other => panic!("expected Type21, got {other:?}"),
        }
    }

    #[test]
    fn type_21_short_payload_is_rejected() {
        // 271 bits is one short of the 272-bit fixed part.
        let (bits, total) = build_min_payload(21, 992_000_021, 271);
        assert_eq!(
            decode_message(&bits, total, false),
            Err(below_floor(21, 272, 271))
        );
    }

    // -----------------------------------------------------------------
    // Unknown message types route to Other
    // -----------------------------------------------------------------

    #[test]
    fn unknown_type_goes_to_other_with_raw_payload() {
        let (bits, total) = build_unknown(42);
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Other {
                msg_type,
                raw_payload,
                total_bits,
            } => {
                assert_eq!(msg_type, 42);
                assert_eq!(raw_payload, bits);
                assert_eq!(total_bits, total);
            }
            other => panic!("expected Other, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Reserved Type 24 part number routes to Other (falls through — the
    // part-A/B dispatcher surfaces Reserved, and we bucket it into
    // Other so callers only need one catch-all arm for unknowns).
    // -----------------------------------------------------------------

    #[test]
    fn type_24_reserved_part_routes_to_other() {
        let mut w = BitWriter::new();
        w.u(6, 24);
        w.u(2, 0);
        w.u(30, 99);
        w.u(2, 2); // reserved part number
                   // Pad to 168 bits: 128 more.
        w.u(64, 0);
        w.u(64, 0);
        let (bits, total) = w.finish();
        match decode_message(&bits, total, false).unwrap().body {
            AisMessageBody::Other { msg_type, .. } => assert_eq!(msg_type, 24),
            other => panic!("expected Other for reserved Type 24 part, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // is_own_ship propagates unchanged
    // -----------------------------------------------------------------

    #[test]
    fn is_own_ship_propagates_true() {
        let (bits, total) = build_class_a_position_report(1, 1);
        let msg = decode_message(&bits, total, true).unwrap();
        assert!(msg.is_own_ship);
    }

    #[test]
    fn is_own_ship_propagates_false() {
        let (bits, total) = build_class_a_position_report(1, 1);
        let msg = decode_message(&bits, total, false).unwrap();
        assert!(!msg.is_own_ship);
    }

    // -----------------------------------------------------------------
    // Truncated input: too few bits to read msg_type and the
    // repeat indicator
    // -----------------------------------------------------------------

    #[test]
    fn rejects_input_shorter_than_the_msg_type_and_repeat_indicator() {
        let buf = [0u8];
        match decode_message(&buf, 4, false) {
            Err(AisError::PayloadTooShort) => {}
            other => panic!("expected PayloadTooShort, got {other:?}"),
        }
    }

    #[test]
    fn rejects_seven_bits_which_cannot_hold_the_repeat_indicator() {
        // msg_type 42 is not decoded, so only the dispatcher's own
        // floor can reject it: bit 7 is missing.
        let buf = [0b1010_1010]; // top 6 bits = 101010 = 42
        match decode_message(&buf, 7, false) {
            Err(AisError::PayloadTooShort) => {}
            other => panic!("expected PayloadTooShort, got {other:?}"),
        }
    }

    #[test]
    fn eight_bits_of_a_decoded_type_fail_in_the_body_decoder() {
        // 8 bits pass the dispatcher's own floor with msg_type 5. The
        // Type 5 floor is 420 bits, so the dispatcher fails it with that
        // floor; it must not panic between peek and dispatch.
        let mut w = BitWriter::new();
        w.u(6, 5);
        w.u(2, 0);
        let (bits, total) = w.finish();
        assert_eq!(
            decode_message(&bits, total, false),
            Err(below_floor(5, 420, 8))
        );
    }

    #[test]
    fn eight_bits_of_an_unknown_type_give_other_with_the_repeat_indicator() {
        let mut w = BitWriter::new();
        w.u(6, 42);
        w.u(2, 3);
        let (bits, total) = w.finish();
        let msg = decode_message(&bits, total, false).unwrap();
        assert_eq!(msg.repeat_indicator, 3);
        match msg.body {
            AisMessageBody::Other {
                msg_type,
                total_bits,
                ..
            } => {
                assert_eq!(msg_type, 42);
                assert_eq!(total_bits, 8);
            }
            other => panic!("expected Other, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Repeat indicator: bits 6-7 of every message type
    // -----------------------------------------------------------------

    /// Build a 168-bit payload with `msg_type` and `repeat_indicator`
    /// set and every other bit zero.
    fn build_with_repeat_indicator(
        msg_type: u8,
        repeat_indicator: u8,
    ) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, u64::from(msg_type));
        w.u(2, u64::from(repeat_indicator));
        w.u(64, 0);
        w.u(64, 0);
        w.u(32, 0);
        w.finish()
    }

    #[test]
    fn a_decoded_type_carries_each_repeat_indicator_value() {
        for repeat_indicator in 0..=3 {
            let (bits, total) = build_with_repeat_indicator(1, repeat_indicator);
            let msg = decode_message(&bits, total, false).unwrap();
            assert!(matches!(msg.body, AisMessageBody::Type1(_)));
            assert_eq!(msg.repeat_indicator, repeat_indicator);
        }
    }

    #[test]
    fn an_undecoded_type_carries_each_repeat_indicator_value() {
        for repeat_indicator in 0..=3 {
            let (bits, total) = build_with_repeat_indicator(42, repeat_indicator);
            let msg = decode_message(&bits, total, false).unwrap();
            assert!(matches!(msg.body, AisMessageBody::Other { .. }));
            assert_eq!(msg.repeat_indicator, repeat_indicator);
        }
    }

    /// Pins the armored form of a Type 1 payload with repeat indicator
    /// 2 (MMSI 123456789, every other field zero) so the Python unit
    /// test `test_ais_message_repeat_indicator_from_the_parser`
    /// (bindings) can decode the same bits without a Python-side bit
    /// packer.
    #[test]
    fn repeat_indicator_payload_armors_to_known_string() {
        let mut w = BitWriter::new();
        w.u(6, 1);
        w.u(2, 2);
        w.u(30, 123_456_789);
        w.u(64, 0);
        w.u(64, 0);
        w.u(2, 0);
        let (bits, total) = w.finish();
        let armored = b"1Qmg=5@000000000000000000000";
        assert_eq!(
            crate::testing::armor_encode(&bits, total),
            (armored.to_vec(), 0)
        );
        assert_eq!(
            decode_message(&bits, total, false)
                .unwrap()
                .repeat_indicator,
            2
        );
    }

    // -----------------------------------------------------------------
    // Empty slice with bogus total_bits does not panic
    // -----------------------------------------------------------------

    #[test]
    fn empty_slice_with_nonzero_total_bits_is_panic_free() {
        // BitReader saturates past-end reads to zero, so msg_type=0
        // is read and routed to Other.
        let buf: &[u8] = &[];
        match decode_message(buf, 168, false).unwrap().body {
            AisMessageBody::Other { msg_type, .. } => assert_eq!(msg_type, 0),
            other => panic!("expected Other, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // decode(&RawSentence): end-to-end pipeline with the workspace's
    // sample sentence (known Type 1 MMSI 244 708 736)
    // -----------------------------------------------------------------

    #[test]
    fn decode_runs_full_pipeline_on_classic_type1_fixture() {
        let bytes = build_aivdm(1, 1, None, Some(b'A'), b"13aGmP0P00PD;88MD5MTDww@2<0L", 0);
        let raw = parse_raw(&bytes);
        let msg = decode(&raw).unwrap();
        assert!(!msg.is_own_ship);
        match msg.body {
            AisMessageBody::Type1(pra) => assert_eq!(pra.mmsi, 244_708_736),
            other => panic!("expected Type1, got {other:?}"),
        }
    }

    #[test]
    fn decode_sets_is_own_ship_on_aivdo() {
        // Same payload, wrapped as AIVDO instead of AIVDM.
        let bytes = crate::testing::build_with_address(
            b"!",
            b"AIVDO",
            b"1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0",
        );
        let raw = parse_raw(&bytes);
        let msg = decode(&raw).unwrap();
        assert!(msg.is_own_ship);
        assert!(matches!(msg.body, AisMessageBody::Type1(_)));
    }

    #[test]
    fn decode_forwards_non_ais_sentence_error() {
        let bytes =
            crate::testing::build_with_address(b"$", b"GPGGA", b"1,2,3,4,5,6,7,8,9,10,11,12,13,14");
        let raw = parse_raw(&bytes);
        match decode(&raw) {
            Err(AisError::NotAnAisSentence) => {}
            other => panic!("expected NotAnAisSentence, got {other:?}"),
        }
    }

    #[test]
    fn decode_forwards_malformed_wrapper_error() {
        // AIVDM with too few fields.
        let bytes = crate::testing::build_with_address(b"!", b"AIVDM", b"1,1,A");
        let raw = parse_raw(&bytes);
        match decode(&raw) {
            Err(AisError::MalformedWrapper) => {}
            other => panic!("expected MalformedWrapper, got {other:?}"),
        }
    }

    /// The payload decodes in libais 0.17 to mmsi 577305000, accuracy 1,
    /// raim 0, nav status 5, x -6.6667, y 5.0, sog 12, cog 223, gnss 0
    /// (wire bit 1).
    #[test]
    fn decode_runs_full_pipeline_on_type27_fixture() {
        let bytes = build_aivdm(1, 1, None, Some(b'A'), b"K8VSqb9OhH0GL6=v", 0);
        let raw = parse_raw(&bytes);
        let msg = decode(&raw).unwrap();
        assert_eq!(msg.corrections, []);
        match msg.body {
            AisMessageBody::Type27(lr) => {
                assert_eq!(lr.mmsi, 577_305_000);
                assert!(lr.position_accuracy);
                assert!(!lr.raim);
                assert_eq!(
                    lr.navigation_status,
                    marlin_field::FieldState::Value(crate::NavStatus::Moored)
                );
                assert!((lr.longitude_deg.value().unwrap() + 6.666_666_666_666_667).abs() < 1e-9);
                assert!((lr.latitude_deg.value().unwrap() - 5.0).abs() < 1e-9);
                assert_eq!(lr.speed_over_ground_kn.value(), Some(12));
                assert_eq!(lr.course_over_ground_deg.value(), Some(223));
                assert!(lr.high_position_latency);
            }
            other => panic!("expected Type27, got {other:?}"),
        }
    }

    /// libais 0.17 decodes the Type 4 payload to mmsi 2576189, 2020-06-01
    /// 00:00:00, accuracy 0, x 10.487328, y 59.422543, fix type 15,
    /// raim 1. The Type 11 payload is the same bits with the message
    /// type changed.
    #[test]
    fn decode_runs_full_pipeline_on_type4_and_type11_fixtures() {
        for (payload, expect_type_4) in [
            (b"402M??AvAPP000h0MJR07Ug02H0I" as &[u8], true),
            (b";02M??AvAPP000h0MJR07Ug02H0I", false),
        ] {
            let bytes = build_aivdm(1, 1, None, Some(b'A'), payload, 0);
            let raw = parse_raw(&bytes);
            let report = match (decode(&raw).unwrap().body, expect_type_4) {
                (AisMessageBody::Type4(report), true) | (AisMessageBody::Type11(report), false) => {
                    report
                }
                (other, _) => panic!("unexpected body {other:?}"),
            };
            assert_eq!(report.mmsi, 2_576_189);
            assert_eq!(report.year, marlin_field::FieldState::Value(2020));
            assert_eq!(report.month, marlin_field::FieldState::Value(6));
            assert_eq!(report.day, marlin_field::FieldState::Value(1));
            assert_eq!(report.hour, marlin_field::FieldState::Value(0));
            assert_eq!(report.minute, marlin_field::FieldState::Value(0));
            assert_eq!(report.second, marlin_field::FieldState::Value(0));
            assert!(!report.position_accuracy);
            assert!((report.longitude_deg.value().unwrap() - 10.487_328_333).abs() < 1e-6);
            assert!((report.latitude_deg.value().unwrap() - 59.422_543_333).abs() < 1e-6);
            assert_eq!(
                report.epfd,
                marlin_field::FieldState::Value(crate::EpfdType::InternalGnss)
            );
            assert!(report.raim);
        }
    }

    #[test]
    fn type_4_short_payload_is_rejected() {
        let (bits, _) = build_unknown(4);
        assert_eq!(
            decode_message(&bits, 167, false),
            Err(below_floor(4, 168, 167))
        );
    }

    #[test]
    fn decode_forwards_invalid_armor_char_error() {
        // The character '~' (0x7E) is outside the AIS armor alphabet.
        let bytes = build_aivdm(1, 1, None, Some(b'A'), b"~~~", 0);
        let raw = parse_raw(&bytes);
        match decode(&raw) {
            Err(AisError::InvalidArmorChar(0x7E)) => {}
            other => panic!("expected InvalidArmorChar(0x7E), got {other:?}"),
        }
    }

    /// Regression for the v0.1.0 Type 24 Part A bug: real-world Part A
    /// sentences are exactly 160 bits (27 chars × 6 - 2 fill). The
    /// decoder previously enforced a 168-bit floor on both parts and
    /// rejected every Part A frame. Reported by a python-bindings
    /// consumer with a batch of 160 sentences. This test pulls one
    /// exemplar through the full envelope → armor → decode pipeline.
    #[test]
    fn decode_real_world_type_24_part_a_at_160_bits() {
        let bytes = b"!AIVDM,1,1,,A,H42O55i18tMET00000000000000,2*6D";
        let raw = parse_raw(bytes);
        let msg = decode(&raw).expect("real-world Part A must decode");
        match msg.body {
            AisMessageBody::Type24A(part_a) => {
                assert_ne!(part_a.mmsi, 0, "non-zero MMSI from real payload");
            }
            other => panic!("expected Type24A, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Payload length policy, for every typed layout (ADR-0035)
    // -----------------------------------------------------------------

    use crate::{LongPayload, ShortPayload};

    const PAD_6: AisDecodeOptions = AisDecodeOptions {
        short_payload: ShortPayload::Pad { max_bits: 6 },
        long_payload: LongPayload::Accept,
    };

    const LONG_REJECT: AisDecodeOptions = AisDecodeOptions {
        short_payload: ShortPayload::Reject,
        long_payload: LongPayload::Reject,
    };

    /// The error the dispatcher gives for a payload below its floor.
    fn below_floor(msg_type: u8, floor_bits: usize, total_bits: usize) -> AisError {
        AisError::PayloadBelowFloor {
            msg_type,
            floor_bits: u16::try_from(floor_bits).unwrap(),
            total_bits: u16::try_from(total_bits).unwrap(),
        }
    }

    /// `(msg_type, Type 24 part, floor, ceiling)` of every typed layout.
    const LAYOUTS: [(u8, Option<u8>, usize, usize); 13] = [
        (1, None, 168, 168),
        (2, None, 168, 168),
        (3, None, 168, 168),
        (4, None, 168, 168),
        (5, None, 420, 424),
        (9, None, 168, 168),
        (11, None, 168, 168),
        (18, None, 168, 168),
        (19, None, 312, 312),
        (21, None, 272, 360),
        (24, Some(0), 160, 168),
        (24, Some(1), 168, 168),
        (27, None, 96, 96),
    ];

    /// A `total_bits` payload: the header, then a fixed bit pattern, so
    /// every field has a non-zero value to compare.
    fn patterned(msg_type: u8, part: Option<u8>, total_bits: usize) -> (Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, u64::from(msg_type));
        w.u(2, 0);
        w.u(30, 123_456_789);
        let mut remaining = total_bits - 38;
        if let Some(part) = part {
            w.u(2, u64::from(part));
            remaining -= 2;
        }
        while remaining > 0 {
            let n = remaining.min(64);
            w.u(n, 0xA5A5_A5A5_A5A5_A5A5 >> (64 - n));
            remaining -= n;
        }
        w.finish()
    }

    /// `bits` with every bit from `from` on cleared.
    fn zero_from(mut bits: Vec<u8>, from: usize) -> Vec<u8> {
        for pos in from..bits.len() * 8 {
            bits[pos / 8] &= !(0x80 >> (pos % 8));
        }
        bits
    }

    #[test]
    fn payload_inside_the_layout_needs_no_correction() {
        for (msg_type, part, floor, ceiling) in LAYOUTS {
            for total in [floor, ceiling] {
                let (bits, _) = patterned(msg_type, part, total);
                for options in [AisDecodeOptions::default(), PAD_6, LONG_REJECT] {
                    let msg = decode_message_with(&bits, total, false, &options)
                        .unwrap_or_else(|e| panic!("type {msg_type} at {total}: {e}"));
                    assert_eq!(msg.corrections, [], "type {msg_type} at {total}");
                    assert!(!matches!(msg.body, AisMessageBody::Other { .. }));
                }
            }
        }
    }

    #[test]
    fn short_payload_is_rejected_by_default() {
        for (msg_type, part, floor, _) in LAYOUTS {
            let (bits, _) = patterned(msg_type, part, floor);
            for missing in 1..=6 {
                assert_eq!(
                    decode_message(&bits, floor - missing, false),
                    Err(below_floor(msg_type, floor, floor - missing)),
                    "type {msg_type} short by {missing}",
                );
            }
        }
    }

    #[test]
    fn short_payload_within_max_bits_is_padded_with_zeros() {
        for (msg_type, part, floor, _) in LAYOUTS {
            // The buffer still holds the pattern past `total`; padding
            // must read those bits as zeros.
            let (bits, _) = patterned(msg_type, part, floor);
            for missing in 1..=6 {
                let total = floor - missing;
                let msg = decode_message_with(&bits, total, false, &PAD_6)
                    .unwrap_or_else(|e| panic!("type {msg_type} short by {missing}: {e}"));
                assert_eq!(
                    msg.corrections,
                    [AisCorrection::PaddedShort {
                        floor_bits: floor,
                        total_bits: total
                    }],
                    "type {msg_type} short by {missing}",
                );
                let zeroed = zero_from(bits.clone(), total);
                let expected = decode_message(&zeroed, floor, false).unwrap();
                assert_eq!(
                    msg.body, expected.body,
                    "type {msg_type} short by {missing}"
                );
            }
        }
    }

    #[test]
    fn short_payload_beyond_max_bits_is_rejected() {
        for (msg_type, part, floor, _) in LAYOUTS {
            let (bits, _) = patterned(msg_type, part, floor);
            assert_eq!(
                decode_message_with(&bits, floor - 7, false, &PAD_6),
                Err(below_floor(msg_type, floor, floor - 7)),
                "type {msg_type}",
            );
        }
    }

    #[test]
    fn long_payload_is_accepted_and_reported_by_default() {
        for (msg_type, part, _, ceiling) in LAYOUTS {
            let expected = {
                let (bits, _) = patterned(msg_type, part, ceiling);
                decode_message(&bits, ceiling, false).unwrap().body
            };
            for extra in [1, 6, 72] {
                let total = ceiling + extra;
                let (bits, _) = patterned(msg_type, part, total);
                let msg = decode_message(&bits, total, false).unwrap();
                assert_eq!(msg.body, expected, "type {msg_type} long by {extra}");
                assert_eq!(
                    msg.corrections,
                    [AisCorrection::IgnoredTrailing {
                        ceiling_bits: ceiling,
                        total_bits: total
                    }],
                    "type {msg_type} long by {extra}",
                );
            }
        }
    }

    #[test]
    fn long_payload_is_rejected_on_request() {
        for (msg_type, part, _, ceiling) in LAYOUTS {
            let (bits, _) = patterned(msg_type, part, ceiling + 6);
            assert_eq!(
                decode_message_with(&bits, ceiling + 6, false, &LONG_REJECT),
                Err(AisError::PayloadAboveCeiling {
                    msg_type,
                    ceiling_bits: u16::try_from(ceiling).unwrap(),
                    total_bits: u16::try_from(ceiling + 6).unwrap()
                }),
                "type {msg_type}",
            );
        }
    }

    #[test]
    fn pad_never_starts_below_the_mmsi() {
        let pad_all = AisDecodeOptions::default().with_short_payload(ShortPayload::Pad {
            max_bits: usize::MAX,
        });
        let (bits, _) = patterned(18, None, 168);
        assert_eq!(
            decode_message_with(&bits, 37, false, &pad_all),
            Err(below_floor(18, 168, 37))
        );
        let msg = decode_message_with(&bits, 38, false, &pad_all).unwrap();
        match msg.body {
            AisMessageBody::Type18(report) => assert_eq!(report.mmsi, 123_456_789),
            other => panic!("expected Type18, got {other:?}"),
        }
        // A Type 24 also needs its part number.
        let (bits, _) = patterned(24, Some(0), 160);
        assert_eq!(
            decode_message_with(&bits, 39, false, &pad_all),
            Err(below_floor(24, 160, 39))
        );
        assert!(decode_message_with(&bits, 40, false, &pad_all).is_ok());
    }

    #[test]
    fn padded_type_5_keeps_dte_not_available() {
        let (bits, _) = patterned(5, None, 420);
        let msg = decode_message_with(&bits, 416, false, &PAD_6).unwrap();
        match msg.body {
            AisMessageBody::Type5(report) => {
                assert_eq!(report.dte, marlin_field::FieldState::NotAvailable);
            }
            other => panic!("expected Type5, got {other:?}"),
        }
    }

    #[test]
    fn type_24_part_b_pads_only_from_its_own_floor() {
        // 160 bits is Part A's floor but 8 short of Part B's.
        let (bits, _) = patterned(24, Some(1), 168);
        assert_eq!(
            decode_message_with(&bits, 160, false, &PAD_6),
            Err(below_floor(24, 168, 160))
        );
        let pad_8 =
            AisDecodeOptions::default().with_short_payload(ShortPayload::Pad { max_bits: 8 });
        let msg = decode_message_with(&bits, 160, false, &pad_8).unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type24B(_)));
    }

    #[test]
    fn other_payload_carries_no_correction() {
        for (msg_type, part) in [(42, None), (24, Some(2)), (24, Some(3))] {
            let (bits, total) = patterned(msg_type, part, 400);
            for options in [AisDecodeOptions::default(), PAD_6, LONG_REJECT] {
                let msg = decode_message_with(&bits, total, false, &options).unwrap();
                assert!(matches!(msg.body, AisMessageBody::Other { .. }));
                assert_eq!(msg.corrections, []);
            }
        }
        // A reserved Type 24 part below Part A's floor fails as before.
        let (bits, _) = patterned(24, Some(2), 160);
        assert_eq!(
            decode_message(&bits, 159, false),
            Err(below_floor(24, 160, 159))
        );
    }

    /// A Type 18 seen in production one armor character short: 162 bits.
    const TYPE18_162_BITS: &[u8] = b"B3u?640000CVgO8l;8Md6GqUoP0";

    #[test]
    fn type_18_one_character_short_fails_by_default() {
        let raw_bytes = build_aivdm(1, 1, None, Some(b'A'), TYPE18_162_BITS, 0);
        let err = decode(&parse_raw(&raw_bytes)).unwrap_err();
        assert_eq!(err, below_floor(18, 168, 162));
        assert_eq!(
            alloc::string::ToString::to_string(&err),
            "Type 18 payload has 162 bits, below the 168-bit floor"
        );
    }

    #[test]
    fn type_18_one_character_short_fails_under_a_smaller_pad() {
        let raw_bytes = build_aivdm(1, 1, None, Some(b'A'), TYPE18_162_BITS, 0);
        let pad_5 =
            AisDecodeOptions::default().with_short_payload(ShortPayload::Pad { max_bits: 5 });
        assert_eq!(
            decode_with(&parse_raw(&raw_bytes), &pad_5),
            Err(below_floor(18, 168, 162))
        );
    }

    #[test]
    fn type_18_one_character_short_decodes_its_position_when_padded() {
        let raw_bytes = build_aivdm(1, 1, None, Some(b'A'), TYPE18_162_BITS, 0);
        let msg = decode_with(&parse_raw(&raw_bytes), &PAD_6).unwrap();
        assert_eq!(
            msg.corrections,
            [AisCorrection::PaddedShort {
                floor_bits: 168,
                total_bits: 162
            }]
        );
        match msg.body {
            AisMessageBody::Type18(report) => {
                assert_eq!(report.mmsi, 265_537_040);
                assert!((report.longitude_deg.value().unwrap() - 17.131_41).abs() < 1e-5);
                assert!((report.latitude_deg.value().unwrap() - 61.622_838).abs() < 1e-5);
            }
            other => panic!("expected Type18, got {other:?}"),
        }
    }

    /// A "Type 27" seen in production at 168 bits, 72 past its ceiling.
    const TYPE27_168_BITS: &[u8] = b"Kk473MSh6LSggPOtl4qvmEEEOP@h";

    #[test]
    fn type_27_at_168_bits_reports_its_trailing_bits() {
        let raw_bytes = build_aivdm(1, 1, None, Some(b'A'), TYPE27_168_BITS, 0);
        let msg = decode(&parse_raw(&raw_bytes)).unwrap();
        assert!(matches!(msg.body, AisMessageBody::Type27(_)));
        assert_eq!(
            msg.corrections,
            [AisCorrection::IgnoredTrailing {
                ceiling_bits: 96,
                total_bits: 168
            }]
        );
    }

    #[test]
    fn type_27_at_168_bits_fails_under_long_reject() {
        let raw_bytes = build_aivdm(1, 1, None, Some(b'A'), TYPE27_168_BITS, 0);
        assert_eq!(
            decode_with(&parse_raw(&raw_bytes), &LONG_REJECT),
            Err(AisError::PayloadAboveCeiling {
                msg_type: 27,
                ceiling_bits: 96,
                total_bits: 168
            })
        );
    }

    #[test]
    fn payload_above_ceiling_error_names_the_type_and_both_lengths() {
        let err = AisError::PayloadAboveCeiling {
            msg_type: 27,
            ceiling_bits: 96,
            total_bits: 168,
        };
        assert_eq!(
            alloc::string::ToString::to_string(&err),
            "Type 27 payload has 168 bits, above the 96-bit ceiling"
        );
    }

    #[test]
    fn payload_with_no_message_type_is_too_short() {
        // Five bits cannot hold the 6-bit message type, under any policy.
        let pad_all = AisDecodeOptions::default().with_short_payload(ShortPayload::Pad {
            max_bits: usize::MAX,
        });
        for options in [AisDecodeOptions::default(), pad_all, LONG_REJECT] {
            assert_eq!(
                decode_message_with(&[0xFF], 5, false, &options),
                Err(AisError::PayloadTooShort)
            );
        }
        // A per-type decoder called directly names no type either.
        let raw_bytes = build_aivdm(1, 1, None, Some(b'A'), TYPE18_162_BITS, 0);
        let raw = parse_raw(&raw_bytes);
        let header = parse_aivdm_wrapper(&raw).unwrap();
        let (bits, total_bits) = armor::decode(header.payload, header.fill_bits).unwrap();
        assert_eq!(
            decode_position_report_b(&bits, total_bits),
            Err(AisError::PayloadTooShort)
        );
    }

    // -----------------------------------------------------------------
    // The dispatcher and the body decoders agree on the message types
    // -----------------------------------------------------------------

    #[test]
    fn no_payload_fails_as_another_message_type_or_part() {
        // Every message type and part number, at lengths either side of
        // each floor. A body decoder fails a payload that is not its
        // own, so either error here would mean the dispatcher gave a
        // payload to the wrong one.
        for msg_type in 0..64u8 {
            for part_number in 0..4u64 {
                for total_bits in [8, 39, 40, 159, 160, 168, 272, 312, 420, 424] {
                    let mut w = BitWriter::new();
                    w.u(6, u64::from(msg_type));
                    w.u(32, 0);
                    w.u(2, part_number);
                    for _ in 0..6 {
                        w.u(64, 0);
                    }
                    let (bits, _) = w.finish();
                    let result = decode_message(&bits, total_bits, false);
                    assert!(
                        !matches!(
                            result,
                            Err(AisError::WrongMessageType { .. }
                                | AisError::WrongPartNumber { .. })
                        ),
                        "Type {msg_type}, part number {part_number}, {total_bits} bits: {result:?}"
                    );
                }
            }
        }
    }
}
