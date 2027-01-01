//! Types, wire codes and field readers shared across AIS message variants.

use alloc::string::String;
use core::ops::RangeInclusive;

use marlin_field::{FieldState, Invalid, RawCode};

use crate::{AisError, BitReader};

/// Raw wire codes that mean "not available" or "this value or higher".
///
/// Crate-private: a decoded field carries its state as a [`FieldState`],
/// so a client never compares against these. The decoders and their
/// tests spell the codes by name.
pub(crate) mod sentinel {
    /// Longitude "not available": 181° in 1/10 000 minute (28-bit two's
    /// complement).
    pub const LON_NOT_AVAILABLE: i64 = 181 * 600_000;
    /// Latitude "not available": 91° in 1/10 000 minute (27-bit two's
    /// complement).
    pub const LAT_NOT_AVAILABLE: i64 = 91 * 600_000;
    /// Course over ground "not available", in 0.1°.
    pub const COG_NOT_AVAILABLE: u16 = 3600;
    /// True heading "not available", in whole degrees.
    pub const HEADING_NOT_AVAILABLE: u16 = 511;
    /// Vessel speed over ground "not available", in 0.1 kn (Types 1/2/3, 18,
    /// 19).
    pub const SOG_NOT_AVAILABLE: u16 = 1023;
    /// Vessel speed over ground "102.2 kn or higher", in 0.1 kn.
    pub const SOG_OVER_RANGE: u16 = 1022;
    /// Rate of turn "not available" (8-bit two's complement).
    pub const ROT_NOT_AVAILABLE: i8 = -128;
    /// Rate of turn "turning right at more than 5° per 30 s, no turn
    /// indicator".
    pub const ROT_NO_INDICATOR_RIGHT: i8 = 127;
    /// Rate of turn "turning left at more than 5° per 30 s, no turn indicator".
    pub const ROT_NO_INDICATOR_LEFT: i8 = -127;
    /// Navigational status "not defined".
    pub const NAV_STATUS_NOT_AVAILABLE: u8 = 15;
    /// Special manoeuvre indicator "not available".
    pub const MANOEUVRE_NOT_AVAILABLE: u8 = 0;
    /// EPFD type "not available" ("undefined" before edition 6).
    pub const EPFD_NOT_AVAILABLE: u8 = 0;
    /// Ship type "not available".
    pub const SHIP_TYPE_NOT_AVAILABLE: u8 = 0;
    /// IMO number "not available".
    pub const IMO_NOT_AVAILABLE: u32 = 0;
    /// Unit model code "not available": the code Table 78 does not use,
    /// and the model code's share of an all-`@` field.
    pub const UNIT_MODEL_CODE_NOT_AVAILABLE: u8 = 0;
    /// Unit serial number "not available": the serial number's share of
    /// an all-`@` field.
    pub const UNIT_SERIAL_NUMBER_NOT_AVAILABLE: u32 = 0;
    /// UTC year "not available" (Types 4 and 11).
    pub const YEAR_NOT_AVAILABLE: u16 = 0;
    /// Month "not available" (the ETA of Type 5, the UTC date of Types
    /// 4 and 11).
    pub const MONTH_NOT_AVAILABLE: u8 = 0;
    /// Day "not available".
    pub const DAY_NOT_AVAILABLE: u8 = 0;
    /// Hour "not available".
    pub const HOUR_NOT_AVAILABLE: u8 = 24;
    /// Minute "not available", and the UTC second of Types 4 and 11.
    /// The timestamp of a position report has its own codes.
    pub const MINUTE_OR_SECOND_NOT_AVAILABLE: u8 = 60;
    /// Draught "not available", in 0.1 m.
    pub const DRAUGHT_NOT_AVAILABLE: u8 = 0;
    /// Draught "25.5 m or greater", in 0.1 m.
    pub const DRAUGHT_OVER_RANGE: u8 = 255;
    /// SAR aircraft altitude "not available", in metres (Type 9).
    pub const ALTITUDE_NOT_AVAILABLE: u16 = 4095;
    /// SAR aircraft altitude "4094 m or higher".
    pub const ALTITUDE_OVER_RANGE: u16 = 4094;
    /// SAR aircraft speed over ground "not available", in whole knots (Type 9).
    pub const AIRCRAFT_SOG_NOT_AVAILABLE: u16 = 1023;
    /// SAR aircraft speed over ground "1022 kn or higher", in whole knots.
    pub const AIRCRAFT_SOG_OVER_RANGE: u16 = 1022;
    /// Longitude "not available" in 1/10 minute (Type 27): 181° (18-bit
    /// two's complement).
    pub const SATELLITE_LON_NOT_AVAILABLE: i64 = 181 * 600;
    /// Latitude "not available" in 1/10 minute (Type 27): 91° (17-bit
    /// two's complement).
    pub const SATELLITE_LAT_NOT_AVAILABLE: i64 = 91 * 600;
    /// Speed over ground "not available", in whole knots (Type 27).
    pub const SATELLITE_SOG_NOT_AVAILABLE: u8 = 63;
    /// Speed over ground "62 kn or faster", in whole knots (Type 27).
    pub const SATELLITE_SOG_OVER_RANGE: u8 = 62;
    /// Course over ground "not available", in whole degrees (Type 27).
    pub const SATELLITE_COG_NOT_AVAILABLE: u16 = 511;
    /// Dimension "not available" (every 9- and 6-bit field).
    pub const DIMENSION_NOT_AVAILABLE: u16 = 0;
    /// Dimension to bow / stern "511 m or greater" (9-bit fields).
    pub const DIMENSION_LONG_OVER_RANGE: u16 = 511;
    /// Dimension to port / starboard "63 m or greater" (6-bit fields).
    pub const DIMENSION_SHORT_OVER_RANGE: u8 = 63;
    /// Timestamp "not available".
    pub const TIMESTAMP_NOT_AVAILABLE: u8 = 60;
    /// Timestamp "positioning system in manual input mode".
    pub const TIMESTAMP_MANUAL_INPUT: u8 = 61;
    /// Timestamp "positioning system in estimated (dead reckoning) mode".
    pub const TIMESTAMP_DEAD_RECKONING: u8 = 62;
    /// Timestamp "positioning system inoperative".
    pub const TIMESTAMP_INOPERATIVE: u8 = 63;
}

/// Conversion factor from the on-wire ten-thousandths-of-a-minute to
/// decimal degrees (60 minutes × 10 000 = 600 000).
pub(crate) const MINUTES_FRAC_PER_DEGREE: f64 = 600_000.0;

/// Width of the message type at the head of every payload.
pub(crate) const MSG_TYPE_BITS: usize = 6;

/// Longitude in 1/10 000 minute: ±180° defined, +181° not available,
/// every other code invalid.
pub(crate) const LONGITUDE: Partition<f64> = Partition {
    not_available: sentinel::LON_NOT_AVAILABLE,
    over_range: None,
    defined: -180 * 600_000..=180 * 600_000,
    scale: degrees,
};

/// Latitude in 1/10 000 minute: ±90° defined, +91° not available, every
/// other code invalid.
pub(crate) const LATITUDE: Partition<f64> = Partition {
    not_available: sentinel::LAT_NOT_AVAILABLE,
    over_range: None,
    defined: -90 * 600_000..=90 * 600_000,
    scale: degrees,
};

/// Course over ground in 0.1°: 0..=3599 defined, 3600 not available,
/// 3601..=4095 invalid.
pub(crate) const COURSE_OVER_GROUND: Partition<f64> = Partition {
    not_available: sentinel::COG_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 0..=3599,
    scale: tenths,
};

/// True heading in whole degrees: 0..=359 defined, 511 not available,
/// 360..=510 invalid.
pub(crate) const TRUE_HEADING: Partition<u16> = Partition {
    not_available: sentinel::HEADING_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 0..=359,
    scale: whole_u16,
};

/// Vessel speed over ground in 0.1 kn (Types 1/2/3, 18, 19): 0..=1021
/// defined, 1022 at least 102.2 kn, 1023 not available.
pub(crate) const SPEED_OVER_GROUND: Partition<f64> = Partition {
    not_available: sentinel::SOG_NOT_AVAILABLE as i64,
    over_range: Some(sentinel::SOG_OVER_RANGE as i64),
    defined: 0..=1021,
    scale: tenths,
};

/// Month of the year, 4 bits (the ETA of Type 5, the UTC date of Types
/// 4 and 11): 0 not available, 1..=12 defined, 13..=15 invalid.
pub(crate) const MONTH: Partition<u8> = Partition {
    not_available: sentinel::MONTH_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 1..=12,
    scale: whole_u8,
};

/// Day of the month, 5 bits: 0 not available, 1..=31 defined.
pub(crate) const DAY: Partition<u8> = Partition {
    not_available: sentinel::DAY_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 1..=31,
    scale: whole_u8,
};

/// Hour of the day, 5 bits: 24 not available, 0..=23 defined, 25..=31
/// invalid.
pub(crate) const HOUR: Partition<u8> = Partition {
    not_available: sentinel::HOUR_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 0..=23,
    scale: whole_u8,
};

/// Minute of the hour, 6 bits: 60 not available, 0..=59 defined,
/// 61..=63 invalid. The UTC second of Types 4 and 11 has the same
/// codes; the timestamp of a position report does not.
pub(crate) const MINUTE_OR_SECOND: Partition<u8> = Partition {
    not_available: sentinel::MINUTE_OR_SECOND_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 0..=59,
    scale: whole_u8,
};

/// Dimension to bow or stern, 9 bits: 0 not available, 511 at least
/// 511 m.
const DIMENSION_LONG: Partition<u16> = Partition {
    not_available: sentinel::DIMENSION_NOT_AVAILABLE as i64,
    over_range: Some(sentinel::DIMENSION_LONG_OVER_RANGE as i64),
    defined: 1..=510,
    scale: whole_u16,
};

/// Dimension to port or starboard, 6 bits: 0 not available, 63 at
/// least 63 m.
const DIMENSION_SHORT: Partition<u8> = Partition {
    not_available: sentinel::DIMENSION_NOT_AVAILABLE as i64,
    over_range: Some(sentinel::DIMENSION_SHORT_OVER_RANGE as i64),
    defined: 1..=62,
    scale: whole_u8,
};

/// The 6-bit timestamp field of a position report: the second of the
/// UTC minute of the fix, or a status of the positioning system.
///
/// A status-carrying field: codes 61–63 are statuses and decode to a
/// value of this enum, so only code 60 is the not-available field
/// state. Exhaustive: the six-bit code space is fully assigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Timestamp {
    /// Codes 0..=59: the second within the UTC minute of the position
    /// fix.
    Second(u8),
    /// Codes 61..=63: the positioning system reports a status instead of
    /// a second.
    PositioningStatus(PositioningStatus),
}

/// The positioning-system statuses the timestamp field can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PositioningStatus {
    /// 61 — positioning system in manual input mode.
    ManualInput = sentinel::TIMESTAMP_MANUAL_INPUT as isize,
    /// 62 — positioning system in estimated (dead reckoning) mode.
    DeadReckoning = sentinel::TIMESTAMP_DEAD_RECKONING as isize,
    /// 63 — positioning system inoperative.
    Inoperative = sentinel::TIMESTAMP_INOPERATIVE as isize,
}

impl PositioningStatus {
    /// The 6-bit timestamp code this status was decoded from. It is the
    /// discriminant of the variant, so a numeric cast gives it too.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// The variant for a status code; `None` for every other timestamp
    /// code.
    fn from_code(code: u8) -> Option<Self> {
        match code {
            sentinel::TIMESTAMP_MANUAL_INPUT => Some(Self::ManualInput),
            sentinel::TIMESTAMP_DEAD_RECKONING => Some(Self::DeadReckoning),
            sentinel::TIMESTAMP_INOPERATIVE => Some(Self::Inoperative),
            _ => None,
        }
    }
}

/// Transmit power of a station: one bit of Types 1 to 3 and of
/// Type 18 (ITU-R M.1371-6 Tables 46 and 68). Exhaustive: a one-bit
/// field cannot grow.
///
/// Edition 6 took the bit from the spare bits, which a station built
/// to an earlier edition sends as zero. Such a station reads as
/// [`High`](Self::High) whatever its power.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransmitPower {
    /// 0 — high power, the default.
    High,
    /// 1 — low power.
    Low,
}

/// Extent of a station from its position-reference point, as emitted
/// in Type 5 (Class A static), Type 19 (Class B extended position
/// report), Type 21 (aid-to-navigation report) and Type 24 Part B
/// (Class B static part B).
///
/// The four wire fields measure the distances from the position-reference
/// point (typically the antenna) to the bow, stern, port, and
/// starboard edges of the vessel, in metres, and each carries its own
/// field state: `0` is not available and the maximum of each field
/// (511 m or 63 m) is the over-range bound `AtLeast(511)` / `AtLeast(63)`.
/// On a Type 21 they are the extent of the aid; virtual AtoN and
/// reference points send all zeros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::exhaustive_structs)] // four wire fields that fill their 30 bits
pub struct Dimensions {
    /// Distance from position-reference to bow, in metres (9 bits).
    pub to_bow_m: FieldState<u16>,
    /// Distance from position-reference to stern, in metres (9 bits).
    pub to_stern_m: FieldState<u16>,
    /// Distance from position-reference to port side, in metres (6 bits).
    pub to_port_m: FieldState<u8>,
    /// Distance from position-reference to starboard side, in metres
    /// (6 bits).
    pub to_starboard_m: FieldState<u8>,
}

/// Electronic Position-Fixing Device type — 4-bit field in Types 4, 5,
/// 11, 19, 21 and 24 Part B.
///
/// Read against edition 6 for every station (ITU-R M.1371-6 Table 50
/// gives the codes, and Table 49 the same ones for Types 4 and 11).
/// Code 0 is the not-available field state and the reserved codes 10
/// and 11 are the invalid field state with the raw code; neither is a
/// variant. `#[non_exhaustive]` because a future edition may assign one
/// of the reserved codes, as edition 6 assigned 9 and 12 to 14.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EpfdType {
    /// 1 — GPS.
    Gps = 1,
    /// 2 — GLONASS.
    Glonass = 2,
    /// 3 — combined GNSS. Edition 5 gave it as combined GPS/GLONASS.
    #[doc(alias = "CombinedGpsGlonass")]
    CombinedGnss = 3,
    /// 4 — Loran. Edition 5 gave it as Loran-C.
    #[doc(alias = "LoranC")]
    Loran = 4,
    /// 5 — Chayka.
    Chayka = 5,
    /// 6 — integrated navigation system, which edition 6 abbreviates
    /// INS. Code 13 is the inertial navigation system.
    IntegratedNavigation = 6,
    /// 7 — manually inputted: a surveyed or charted position.
    Surveyed = 7,
    /// 8 — Galileo.
    Galileo = 8,
    /// 9 — BDS, the BeiDou navigation satellite system.
    #[doc(alias = "BeiDou")]
    Bds = 9,
    /// 12 — integrated PNT (positioning, navigation and timing) system.
    IntegratedPnt = 12,
    /// 13 — inertial navigation system. Code 6 is the integrated
    /// navigation system.
    InertialNavigation = 13,
    /// 14 — terrestrial radio navigation system.
    TerrestrialRadioNavigation = 14,
    /// 15 — internal GNSS.
    InternalGnss = 15,
}

impl EpfdType {
    /// The 4-bit wire code this variant was decoded from. It is the
    /// discriminant of the variant, so a numeric cast gives it too.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// The variant for a defined 4-bit code; `None` for the
    /// not-available code 0 and the reserved codes 10 and 11.
    pub(crate) fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Gps),
            2 => Some(Self::Glonass),
            3 => Some(Self::CombinedGnss),
            4 => Some(Self::Loran),
            5 => Some(Self::Chayka),
            6 => Some(Self::IntegratedNavigation),
            7 => Some(Self::Surveyed),
            8 => Some(Self::Galileo),
            9 => Some(Self::Bds),
            12 => Some(Self::IntegratedPnt),
            13 => Some(Self::InertialNavigation),
            14 => Some(Self::TerrestrialRadioNavigation),
            15 => Some(Self::InternalGnss),
            _ => None,
        }
    }
}

/// The code-space partition of one numeric wire field: which raw code
/// is not available, which (if any) is the over-range bound, which
/// range the specification defines, and how a defined code scales to
/// engineering units.
///
/// [`read`](Self::read) applies the partition in that order: the
/// not-available code, then the over-range code (whose bound is the
/// scaled code), then the defined range as a value, and every other
/// code inside the field's width as `Invalid(Undefined(RawCode))`. The
/// raw code is always the wire integer, never the scaled value.
pub(crate) struct Partition<T> {
    pub(crate) not_available: i64,
    pub(crate) over_range: Option<i64>,
    pub(crate) defined: RangeInclusive<i64>,
    pub(crate) scale: fn(i64) -> T,
}

impl<T> Partition<T> {
    /// Partition an unsigned wire read.
    pub(crate) fn read(&self, raw: u64) -> FieldState<T> {
        // No partitioned field is wider than 30 bits; the fallback is
        // unreachable and would read as invalid.
        self.read_signed(i64::try_from(raw).unwrap_or(i64::MAX))
    }

    /// Partition a two's-complement wire read.
    pub(crate) fn read_signed(&self, raw: i64) -> FieldState<T> {
        if raw == self.not_available {
            FieldState::NotAvailable
        } else if self.over_range == Some(raw) {
            FieldState::AtLeast((self.scale)(raw))
        } else if self.defined.contains(&raw) {
            FieldState::Value((self.scale)(raw))
        } else {
            FieldState::Invalid(Invalid::Undefined(RawCode(raw)))
        }
    }
}

/// Whether `mmsi` identifies an auxiliary craft attached to a mother
/// ship (`98MIDxxxx`, the gpsd and USCG convention; ADR-0002).
///
/// A Type 24 Part B from such an MMSI carries the mother ship's MMSI in
/// the bits that otherwise hold dimensions.
#[must_use]
pub const fn is_auxiliary_craft_mmsi(mmsi: u32) -> bool {
    mmsi / 10_000_000 == 98
}

/// Give the message type of a payload, or fail one whose message type
/// is not one of `takes`. Every body decoder calls this with the
/// numbers [`decode_message`](crate::decode_message) matches to pick
/// it. A payload too short to hold the message type is too short: read
/// past its end, the bits would give a message type nobody sent.
pub(crate) fn check_message_type(
    bits: &[u8],
    total_bits: usize,
    takes: &[u8],
) -> Result<u8, AisError> {
    if total_bits < MSG_TYPE_BITS {
        return Err(AisError::PayloadTooShort);
    }
    let got = (BitReader::new(bits, total_bits).u(MSG_TYPE_BITS) & 0x3F) as u8;
    if takes.contains(&got) {
        return Ok(got);
    }
    Err(AisError::WrongMessageType { got })
}

/// Fail a payload of `msg_type` that has fewer bits than `floor_bits`,
/// the floor of the body decoder that calls this.
pub(crate) const fn check_floor(
    msg_type: u8,
    total_bits: usize,
    floor_bits: usize,
) -> Result<(), AisError> {
    if total_bits < floor_bits {
        return Err(AisError::PayloadBelowFloor {
            msg_type,
            floor_bits,
            total_bits,
        });
    }
    Ok(())
}

/// Decode a coded field: `not_available` is the one
/// not-available code, `from_code` names the defined codes, and every
/// other code is `Invalid(Undefined(RawCode(code)))`.
pub(crate) fn coded<E>(
    raw: u64,
    not_available: u8,
    from_code: fn(u8) -> Option<E>,
) -> FieldState<E> {
    // Every coded field is at most 8 bits wide; the fallback is unreachable.
    let code = u8::try_from(raw).unwrap_or(u8::MAX);
    if code == not_available {
        return FieldState::NotAvailable;
    }
    from_code(code).map_or(
        FieldState::Invalid(Invalid::Undefined(RawCode(code.into()))),
        FieldState::Value,
    )
}

/// Decode the 6-bit timestamp field: 60 is not available, 61..=63 are
/// positioning statuses, every other code is a second.
pub(crate) fn timestamp(raw: u64) -> FieldState<Timestamp> {
    coded(raw, sentinel::TIMESTAMP_NOT_AVAILABLE, |code| {
        Some(
            PositioningStatus::from_code(code)
                .map_or(Timestamp::Second(code), Timestamp::PositioningStatus),
        )
    })
}

/// Decode the 4-bit EPFD field at the reader's current position.
pub(crate) fn read_epfd(r: &mut BitReader<'_>) -> FieldState<EpfdType> {
    coded(r.u(4), sentinel::EPFD_NOT_AVAILABLE, EpfdType::from_code)
}

/// Read the transmit power bit at the reader's current position.
pub(crate) fn read_transmit_power(r: &mut BitReader<'_>) -> TransmitPower {
    if r.b() {
        TransmitPower::Low
    } else {
        TransmitPower::High
    }
}

/// Read the 30-bit dimension block (A 9, B 9, C 6, D 6 bits) at the
/// reader's current position.
pub(crate) fn read_dimensions(r: &mut BitReader<'_>) -> Dimensions {
    Dimensions {
        to_bow_m: DIMENSION_LONG.read(r.u(9)),
        to_stern_m: DIMENSION_LONG.read(r.u(9)),
        to_port_m: DIMENSION_SHORT.read(r.u(6)),
        to_starboard_m: DIMENSION_SHORT.read(r.u(6)),
    }
}

/// Trim an AIS 6-bit string (decoded from [`crate::BitReader::string`])
/// to its field state: `NotAvailable` when the content is entirely
/// padding, else the trimmed text as a value.
///
/// AIS pads short strings with `@` (value 0) at the end and sometimes
/// with trailing spaces. A field consisting solely of these characters
/// means "not available".
pub(crate) fn trim_ais_string(s: String) -> FieldState<String> {
    let trimmed_len = s.trim_end_matches(['@', ' ']).len();
    if trimmed_len == 0 {
        FieldState::NotAvailable
    } else {
        let mut out = s;
        out.truncate(trimmed_len);
        FieldState::Value(out)
    }
}

/// Tenths of a unit to the unit.
#[expect(clippy::cast_precision_loss, reason = "a 12-bit raw is exact in f64")]
pub(crate) fn tenths(raw: i64) -> f64 {
    (raw as f64) / 10.0
}

/// A whole-unit code of at most 16 bits.
#[expect(clippy::cast_sign_loss, reason = "the mask leaves 0..=65_535")]
pub(crate) fn whole_u16(raw: i64) -> u16 {
    (raw & 0xFFFF) as u16
}

/// A whole-unit code of at most 8 bits.
#[expect(clippy::cast_sign_loss, reason = "the mask leaves 0..=255")]
pub(crate) fn whole_u8(raw: i64) -> u8 {
    (raw & 0xFF) as u8
}

/// 1/10 000 minute to decimal degrees.
#[expect(clippy::cast_precision_loss, reason = "a 28-bit raw is exact in f64")]
fn degrees(raw: i64) -> f64 {
    (raw as f64) / MINUTES_FRAC_PER_DEGREE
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
    use crate::testing::{dimensions_not_available, BitWriter};

    #[test]
    fn read_dimensions_zeros_are_not_available() {
        let mut w = BitWriter::new();
        w.u(30, 0);
        let (bits, total) = w.finish();
        let mut r = BitReader::new(&bits, total);
        assert_eq!(read_dimensions(&mut r), dimensions_not_available());
    }

    #[test]
    fn read_dimensions_maxima_are_over_range_bounds_and_neighbours_values() {
        let mut w = BitWriter::new();
        w.u(9, u64::from(sentinel::DIMENSION_LONG_OVER_RANGE));
        w.u(9, 510);
        w.u(6, u64::from(sentinel::DIMENSION_SHORT_OVER_RANGE));
        w.u(6, 62);
        let (bits, total) = w.finish();
        let mut r = BitReader::new(&bits, total);
        assert_eq!(
            read_dimensions(&mut r),
            Dimensions {
                to_bow_m: FieldState::AtLeast(511),
                to_stern_m: FieldState::Value(510),
                to_port_m: FieldState::AtLeast(63),
                to_starboard_m: FieldState::Value(62),
            }
        );
    }

    #[test]
    fn epfd_code_round_trips_every_defined_variant() {
        for code in [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13, 14, 15] {
            assert_eq!(EpfdType::from_code(code).unwrap().code(), code);
        }
        for code in [0u8, 10, 11] {
            assert_eq!(EpfdType::from_code(code), None, "code {code}");
        }
    }

    #[test]
    fn epfd_codes_that_edition_6_assigned_name_their_system() {
        assert_eq!(EpfdType::from_code(9), Some(EpfdType::Bds));
        assert_eq!(EpfdType::from_code(12), Some(EpfdType::IntegratedPnt));
        assert_eq!(EpfdType::from_code(13), Some(EpfdType::InertialNavigation));
        assert_eq!(
            EpfdType::from_code(14),
            Some(EpfdType::TerrestrialRadioNavigation)
        );
    }

    #[test]
    fn positioning_status_code_names_the_three_timestamp_statuses() {
        assert_eq!(PositioningStatus::ManualInput.code(), 61);
        assert_eq!(PositioningStatus::DeadReckoning.code(), 62);
        assert_eq!(PositioningStatus::Inoperative.code(), 63);
    }

    #[test]
    fn a_numeric_cast_of_an_epfd_type_is_its_code() {
        let mut variants = 0;
        for code in 0..=u8::MAX {
            if let Some(epfd) = EpfdType::from_code(code) {
                assert_eq!(epfd as u8, code);
                variants += 1;
            }
        }
        assert_eq!(variants, 13);
    }

    #[test]
    fn a_numeric_cast_of_a_positioning_status_is_its_code() {
        let mut variants = 0;
        for code in 0..=u8::MAX {
            if let Some(status) = PositioningStatus::from_code(code) {
                assert_eq!(status as u8, code);
                variants += 1;
            }
        }
        assert_eq!(variants, 3);
    }

    #[test]
    fn auxiliary_craft_mmsi_boundaries() {
        assert!(!is_auxiliary_craft_mmsi(979_999_999));
        assert!(is_auxiliary_craft_mmsi(980_000_000));
        assert!(is_auxiliary_craft_mmsi(989_999_999));
        assert!(!is_auxiliary_craft_mmsi(990_000_000));
    }

    #[test]
    fn trim_ais_string_strips_padding_and_spaces() {
        assert_eq!(
            trim_ais_string("NAME@@  @".into()),
            FieldState::Value(String::from("NAME"))
        );
        assert_eq!(trim_ais_string("@@@@".into()), FieldState::NotAvailable);
    }
}
