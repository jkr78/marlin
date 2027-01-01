//! AIS satellite message — AIS message Type 27.
//!
//! 96-bit payload (ITU-R M.1371-6 §A7-3.25, Table 83). A Class A or
//! Class B "SO" station sends it for detection at long range, typically
//! by satellite: the content of a Class A position report in 96 bits,
//! with the position in 1/10 minute, the speed in whole knots and the
//! course in whole degrees. It has no timestamp, true heading or rate
//! of turn; the receiver supplies the time.
//!
//! Receivers also hand the message over at 168 bits, a full slot. The
//! 72 bits past the layout are what followed the message on the air,
//! and are not read.
//!
//! Before edition 6 the standard named it the long-range broadcast
//! message.

use marlin_field::FieldState;

use crate::shared_types::{
    check_floor, check_message_type, coded, sentinel, whole_u16, whole_u8, Partition,
};
use crate::{AisError, BitReader, NavStatus};

/// The floor of Type 27, which is the length of its layout (ITU-R
/// M.1371-6 §A7-3.25, Table 83).
pub const SATELLITE_MESSAGE_BITS: usize = 96;

/// Conversion factor from the on-wire tenths of a minute to decimal
/// degrees (60 minutes × 10 = 600).
const TENTH_MINUTES_PER_DEGREE: f64 = 600.0;

/// Longitude in 1/10 minute, 18 bits: ±180° defined, +181° not
/// available, every other code invalid.
const SATELLITE_LONGITUDE: Partition<f64> = Partition {
    not_available: sentinel::SATELLITE_LON_NOT_AVAILABLE,
    over_range: None,
    defined: -180 * 600..=180 * 600,
    scale: degrees_from_tenth_minutes,
};

/// Latitude in 1/10 minute, 17 bits: ±90° defined, +91° not available,
/// every other code invalid.
const SATELLITE_LATITUDE: Partition<f64> = Partition {
    not_available: sentinel::SATELLITE_LAT_NOT_AVAILABLE,
    over_range: None,
    defined: -90 * 600..=90 * 600,
    scale: degrees_from_tenth_minutes,
};

/// Speed over ground in whole knots, 6 bits: 0..=61 defined, 62 at
/// least 62 kn, 63 not available.
const SATELLITE_SPEED_OVER_GROUND: Partition<u8> = Partition {
    not_available: sentinel::SATELLITE_SOG_NOT_AVAILABLE as i64,
    over_range: Some(sentinel::SATELLITE_SOG_OVER_RANGE as i64),
    defined: 0..=61,
    scale: whole_u8,
};

/// Course over ground in whole degrees, 9 bits: 0..=359 defined, 511
/// not available, 360..=510 invalid.
const SATELLITE_COURSE_OVER_GROUND: Partition<u16> = Partition {
    not_available: sentinel::SATELLITE_COG_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 0..=359,
    scale: whole_u16,
};

/// Position latency, one bit of Type 27 (ITU-R M.1371-6 Table 83):
/// whether the reported position is less or more than 5 seconds old.
/// Exhaustive: a one-bit field cannot grow.
///
/// The standard gives no code to a latency of exactly 5 seconds. gpsd
/// and libais name the bit GNSS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionLatency {
    /// 0 — the reported position latency is less than 5 seconds.
    LessThan5Seconds = 0,
    /// 1 — the reported position latency is greater than 5 seconds,
    /// the default.
    GreaterThan5Seconds = 1,
}

impl PositionLatency {
    /// The wire code of this variant. It is the discriminant of the
    /// variant, so a numeric cast gives it too.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// Decoded AIS satellite message: the body of a Type 27.
///
/// The speed and the course are whole numbers, as they are on the wire,
/// where a Class A position report has tenths. The message has no
/// timestamp, true heading or rate of turn, and the struct has no such
/// fields.
///
/// The standard asks for a repeat indicator of 3 on every Type 27, and
/// stations send others. It is on [`AisMessage`](crate::AisMessage) as
/// sent, and is not checked.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
#[doc(alias = "long range")]
pub struct SatelliteMessage {
    /// Maritime Mobile Service Identity of the reporting station.
    pub mmsi: u32,
    /// Position accuracy flag: `true` for DGNSS-corrected fixes.
    pub position_accuracy: bool,
    /// RAIM (Receiver Autonomous Integrity Monitoring) flag.
    pub raim: bool,
    /// Navigational status. Code 15 (not defined) is not available; the
    /// reserved codes 9, 10 and 13 are invalid with the raw code.
    pub navigation_status: FieldState<NavStatus>,
    /// Longitude in signed decimal degrees (east positive), sent in
    /// 1/10 minute. Not available on `181°`, which a station also
    /// sends for a position older than 6 hours; invalid with the raw
    /// code (in 1/10 minute) on any other code beyond ±180°.
    pub longitude_deg: FieldState<f64>,
    /// Latitude in signed decimal degrees (north positive), sent in
    /// 1/10 minute. Not available on `91°`, which a station also sends
    /// for a position older than 6 hours; invalid with the raw code on
    /// any other code beyond ±90°.
    pub latitude_deg: FieldState<f64>,
    /// Speed over ground in **whole knots**. Not available on `63`;
    /// `AtLeast(62)` on the over-range code `62`.
    pub speed_over_ground_kn: FieldState<u8>,
    /// Course over ground in **whole degrees** (0..=359). Not available
    /// on `511`; invalid on `360..=510`.
    pub course_over_ground_deg: FieldState<u16>,
    /// Whether the reported position is less or more than 5 seconds
    /// old.
    pub position_latency: PositionLatency,
}

/// Decode a Type 27 AIS satellite message.
///
/// Bits past 96 are ignored: a receiver may hand the message over at
/// 168 bits.
///
/// # Errors
///
/// - [`AisError::PayloadTooShort`] if `total_bits < 6`.
/// - [`AisError::WrongMessageType`] if the payload is not a Type 27.
/// - [`AisError::PayloadBelowFloor`] if `total_bits < 96`.
pub fn decode_satellite_message(
    bits: &[u8],
    total_bits: usize,
) -> Result<SatelliteMessage, AisError> {
    let msg_type = check_message_type(bits, total_bits, &[27])?;
    check_floor(msg_type, total_bits, SATELLITE_MESSAGE_BITS)?;
    let mut r = BitReader::new(bits, total_bits);
    r.skip(6); // message type, checked above
    r.skip(2); // repeat indicator
    let mmsi = (r.u(30) & 0xFFFF_FFFF) as u32;
    let position_accuracy = r.b();
    let raim = r.b();
    let navigation_status = coded(
        r.u(4),
        sentinel::NAV_STATUS_NOT_AVAILABLE,
        NavStatus::from_code,
    );
    let longitude_deg = SATELLITE_LONGITUDE.read_signed(r.i(18));
    let latitude_deg = SATELLITE_LATITUDE.read_signed(r.i(17));
    let speed_over_ground_kn = SATELLITE_SPEED_OVER_GROUND.read(r.u(6));
    let course_over_ground_deg = SATELLITE_COURSE_OVER_GROUND.read(r.u(9));
    let position_latency = if r.b() {
        PositionLatency::GreaterThan5Seconds
    } else {
        PositionLatency::LessThan5Seconds
    };
    // The spare bit that ends the layout is not read.

    Ok(SatelliteMessage {
        mmsi,
        position_accuracy,
        raim,
        navigation_status,
        longitude_deg,
        latitude_deg,
        speed_over_ground_kn,
        course_over_ground_deg,
        position_latency,
    })
}

/// 1/10 minute to decimal degrees.
#[expect(clippy::cast_precision_loss, reason = "an 18-bit raw is exact in f64")]
fn degrees_from_tenth_minutes(raw: i64) -> f64 {
    (raw as f64) / TENTH_MINUTES_PER_DEGREE
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::testing::{armor_encode, payload_of_type, sentence_bits, undefined, BitWriter};

    /// Every Table 83 field a test may want to vary.
    struct Fields {
        repeat_indicator: u8,
        mmsi: u32,
        pos_acc: bool,
        raim: bool,
        nav_status: u8,
        lon_raw: i64,
        lat_raw: i64,
        speed: u8,
        course: u16,
        latency: bool,
        spare: u8,
    }

    impl Default for Fields {
        fn default() -> Self {
            Self {
                repeat_indicator: 3,
                mmsi: 227_000_027,
                pos_acc: false,
                raim: false,
                nav_status: 0,
                lon_raw: 0,
                lat_raw: 0,
                speed: 0,
                course: 0,
                latency: false,
                spare: 0,
            }
        }
    }

    /// Pack `f` into a 96-bit payload (ITU-R M.1371-6 Table 83).
    fn build(f: &Fields) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 27);
        w.u(2, u64::from(f.repeat_indicator));
        w.u(30, u64::from(f.mmsi));
        w.b(f.pos_acc);
        w.b(f.raim);
        w.u(4, u64::from(f.nav_status));
        w.i(18, f.lon_raw);
        w.i(17, f.lat_raw);
        w.u(6, u64::from(f.speed));
        w.u(9, u64::from(f.course));
        w.b(f.latency);
        w.u(1, u64::from(f.spare));
        w.finish()
    }

    fn decode(f: &Fields) -> SatelliteMessage {
        let (bits, total) = build(f);
        decode_satellite_message(&bits, total).unwrap()
    }

    /// A recorded sentence of gpsd `test/sample.aivdm` (BSD-2-Clause),
    /// which calls it the only Type 27 of 96 bits in more than 25
    /// million messages; values from its `.chk` file: 154.201667°W
    /// 87.065°N, restricted manoeuvrability, stopped.
    #[test]
    fn gpsd_vector_96_bits() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,A,KCQ9r=hrFUnH7P00,0*41");
        let msg = decode_satellite_message(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 236_091_959);
        assert!(!msg.position_accuracy);
        assert!(!msg.raim);
        assert_eq!(
            msg.navigation_status,
            FieldState::Value(NavStatus::RestrictedManoeuvrability)
        );
        assert!((msg.longitude_deg.value().unwrap() + 154.201_667).abs() < 1e-6);
        assert_eq!(msg.latitude_deg, FieldState::Value(87.065));
        assert_eq!(msg.speed_over_ground_kn, FieldState::Value(0));
        assert_eq!(msg.course_over_ground_deg, FieldState::Value(0));
        assert_eq!(msg.position_latency, PositionLatency::LessThan5Seconds);
    }

    /// A recorded sentence of gpsd `test/sample.aivdm` (BSD-2-Clause):
    /// a Type 27 handed over at 168 bits, with the spare bit set.
    /// 137.023333°E 4.84°N, not under command, 57 kn on course 167°.
    /// The 72 bits past the layout hold no frame check sequence of the
    /// first 96.
    #[test]
    fn gpsd_vector_168_bits() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,B,KC5E2b@U19PFdLbMuc5=ROv62<7m,0*16");
        assert_eq!(total, 168);
        let msg = decode_satellite_message(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 206_914_217);
        assert!(!msg.position_accuracy);
        assert!(!msg.raim);
        assert_eq!(
            msg.navigation_status,
            FieldState::Value(NavStatus::NotUnderCommand)
        );
        assert!((msg.longitude_deg.value().unwrap() - 137.023_333).abs() < 1e-6);
        assert_eq!(msg.latitude_deg, FieldState::Value(4.84));
        assert_eq!(msg.speed_over_ground_kn, FieldState::Value(57));
        assert_eq!(msg.course_over_ground_deg, FieldState::Value(167));
        assert_eq!(msg.position_latency, PositionLatency::LessThan5Seconds);
    }

    /// A sentence of pull request #2, a seed of its fuzz corpus, its
    /// origin not stated: 96 bits with round raw codes (longitude
    /// -4000, latitude 3000), the position accuracy flag and the
    /// position latency bit set. Moored, 12 kn on course 223°.
    #[test]
    fn contributed_vector_96_bits_with_the_latency_bit_set() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,A,K8VSqb9OhH0GL6=v,0*53");
        let msg = decode_satellite_message(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 577_305_000);
        assert!(msg.position_accuracy);
        assert!(!msg.raim);
        assert_eq!(msg.navigation_status, FieldState::Value(NavStatus::Moored));
        assert!((msg.longitude_deg.value().unwrap() + 6.666_667).abs() < 1e-6);
        assert_eq!(msg.latitude_deg, FieldState::Value(5.0));
        assert_eq!(msg.speed_over_ground_kn, FieldState::Value(12));
        assert_eq!(msg.course_over_ground_deg, FieldState::Value(223));
        assert_eq!(msg.position_latency, PositionLatency::GreaterThan5Seconds);
    }

    /// A payload of pull request #10, said to be seen in production:
    /// 168 bits, of which the 16 past the layout are the frame check
    /// sequence of the message (CRC-16/X-25 over the first 12 bytes is
    /// 0x4ED0, sent low byte first) and the rest an end flag, a
    /// training sequence, a start flag and the head of the next burst.
    /// 2.75°E 51.145°N, stopped, with the navigational status and the
    /// course not available.
    #[test]
    fn contributed_vector_168_bits_with_its_frame_check_sequence() {
        let (bits, total) = crate::armor::decode(b"Kk473MSh6LSggPOtl4qvmEEEOP@h", 0).unwrap();
        assert_eq!(total, 168);
        assert_eq!(
            bits[12..],
            [0xD0, 0x4E, 0x7E, 0xD5, 0x55, 0x55, 0x7E, 0x04, 0x30]
        );
        let msg = decode_satellite_message(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 205_636_470);
        assert!(!msg.position_accuracy);
        assert!(!msg.raim);
        assert_eq!(msg.navigation_status, FieldState::NotAvailable);
        assert_eq!(msg.longitude_deg, FieldState::Value(2.75));
        assert_eq!(msg.latitude_deg, FieldState::Value(51.145));
        assert_eq!(msg.speed_over_ground_kn, FieldState::Value(0));
        assert_eq!(msg.course_over_ground_deg, FieldState::NotAvailable);
        assert_eq!(msg.position_latency, PositionLatency::LessThan5Seconds);
    }

    #[test]
    fn longitude_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(0.0)),
            (1, FieldState::Value(1.0 / 600.0)),
            (180 * 600, FieldState::Value(180.0)),
            (-180 * 600, FieldState::Value(-180.0)),
            (181 * 600, FieldState::NotAvailable),
            (180 * 600 + 1, FieldState::Invalid(undefined(180 * 600 + 1))),
            (
                -180 * 600 - 1,
                FieldState::Invalid(undefined(-180 * 600 - 1)),
            ),
            // The ends of the 18-bit field.
            (131_071, FieldState::Invalid(undefined(131_071))),
            (-131_072, FieldState::Invalid(undefined(-131_072))),
        ] {
            let msg = decode(&Fields {
                lon_raw: raw,
                ..Fields::default()
            });
            assert_eq!(msg.longitude_deg, expected, "raw {raw}");
            assert_eq!(msg.latitude_deg, FieldState::Value(0.0));
        }
    }

    #[test]
    fn latitude_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(0.0)),
            (-1, FieldState::Value(-1.0 / 600.0)),
            (90 * 600, FieldState::Value(90.0)),
            (-90 * 600, FieldState::Value(-90.0)),
            (91 * 600, FieldState::NotAvailable),
            (90 * 600 + 1, FieldState::Invalid(undefined(90 * 600 + 1))),
            (-90 * 600 - 1, FieldState::Invalid(undefined(-90 * 600 - 1))),
            // The ends of the 17-bit field.
            (65_535, FieldState::Invalid(undefined(65_535))),
            (-65_536, FieldState::Invalid(undefined(-65_536))),
        ] {
            let msg = decode(&Fields {
                lat_raw: raw,
                ..Fields::default()
            });
            assert_eq!(msg.latitude_deg, expected, "raw {raw}");
            assert_eq!(msg.longitude_deg, FieldState::Value(0.0));
        }
    }

    #[test]
    fn speed_over_ground_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(0)),
            (61, FieldState::Value(61)),
            (62, FieldState::AtLeast(62)),
            (63, FieldState::NotAvailable),
        ] {
            let msg = decode(&Fields {
                speed: raw,
                ..Fields::default()
            });
            assert_eq!(msg.speed_over_ground_kn, expected, "raw {raw}");
        }
    }

    #[test]
    fn course_over_ground_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(0)),
            (359, FieldState::Value(359)),
            (360, FieldState::Invalid(undefined(360))),
            (510, FieldState::Invalid(undefined(510))),
            (511, FieldState::NotAvailable),
        ] {
            let msg = decode(&Fields {
                course: raw,
                ..Fields::default()
            });
            assert_eq!(msg.course_over_ground_deg, expected, "raw {raw}");
        }
    }

    #[test]
    fn navigation_status_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(NavStatus::Underway)),
            (8, FieldState::Value(NavStatus::UnderwaySailing)),
            (9, FieldState::Invalid(undefined(9))),
            (13, FieldState::Invalid(undefined(13))),
            (14, FieldState::Value(NavStatus::AisSartActive)),
            (15, FieldState::NotAvailable),
        ] {
            let msg = decode(&Fields {
                nav_status: raw,
                ..Fields::default()
            });
            assert_eq!(msg.navigation_status, expected, "raw {raw}");
        }
    }

    #[test]
    fn flags_are_read_from_their_own_bits() {
        let msg = decode(&Fields {
            pos_acc: true,
            ..Fields::default()
        });
        assert!(msg.position_accuracy);
        assert!(!msg.raim);

        let msg = decode(&Fields {
            raim: true,
            ..Fields::default()
        });
        assert!(msg.raim);
        assert!(!msg.position_accuracy);
        assert_eq!(
            msg.navigation_status,
            FieldState::Value(NavStatus::Underway)
        );
    }

    #[test]
    fn position_latency_reads_less_than_5_seconds_on_0_and_greater_on_1() {
        let msg = decode(&Fields {
            latency: false,
            ..Fields::default()
        });
        assert_eq!(msg.position_latency, PositionLatency::LessThan5Seconds);
        assert_eq!(msg.position_latency.code(), 0);

        let msg = decode(&Fields {
            latency: true,
            ..Fields::default()
        });
        assert_eq!(msg.position_latency, PositionLatency::GreaterThan5Seconds);
        assert_eq!(msg.position_latency.code(), 1);
        assert_eq!(msg.course_over_ground_deg, FieldState::Value(0));
    }

    #[test]
    fn spare_bit_is_not_read() {
        let msg = decode(&Fields {
            spare: 1,
            ..Fields::default()
        });
        assert_eq!(msg.position_latency, PositionLatency::LessThan5Seconds);
        assert_eq!(msg, decode(&Fields::default()));
    }

    #[test]
    fn repeat_indicator_is_not_checked() {
        let with_repeat_indicator_3 = decode(&Fields::default());
        for repeat_indicator in 0..3 {
            let msg = decode(&Fields {
                repeat_indicator,
                ..Fields::default()
            });
            assert_eq!(
                msg, with_repeat_indicator_3,
                "repeat indicator {repeat_indicator}"
            );
        }
    }

    /// Pins the armored form of a Type 27 whose every partitioned field
    /// carries an undefined or over-range code, so the Python test
    /// `test_satellite_message_keeps_the_raw_code_of_an_invalid_field`
    /// (bindings) can decode the same bits without a Python-side bit
    /// packer. No sample has such a code.
    #[test]
    fn undefined_code_payload_armors_to_known_string() {
        let (bits, total) = build(&Fields {
            mmsi: 123_456_789,
            nav_status: 9,
            lon_raw: 180 * 600 + 1,
            lat_raw: 90 * 600 + 1,
            speed: 62,
            course: 360,
            ..Fields::default()
        });
        let armored = b"Kimg=5BFUpFUpwFP";
        assert_eq!(armor_encode(&bits, total), (armored.to_vec(), 0));
        assert_eq!(crate::armor::decode(armored, 0).unwrap(), (bits, total));
    }

    #[test]
    fn payload_below_the_floor_fails() {
        let (bits, _) = build(&Fields::default());
        assert_eq!(
            decode_satellite_message(&bits, SATELLITE_MESSAGE_BITS - 1),
            Err(AisError::PayloadBelowFloor {
                msg_type: 27,
                floor_bits: 96,
                total_bits: 95,
            })
        );
    }

    #[test]
    fn longer_payload_decodes_to_the_body_of_its_first_bits() {
        // The last two bits of the layout are zero and the tail is
        // ones: a read that ran into the tail, or one taken from the
        // end of the payload, would show.
        let (mut bits, total) = build(&Fields {
            course: 359,
            latency: false,
            spare: 0,
            ..Fields::default()
        });
        let at_the_floor = decode_satellite_message(&bits, total).unwrap();
        // 8 bits past the layout, then the 72 of a single-slot message.
        for past in [8, 72] {
            bits.resize(12 + past / 8, 0xFF);
            let longer = decode_satellite_message(&bits, total + past).unwrap();
            assert_eq!(longer, at_the_floor, "{past} bits past the layout");
        }
        assert_eq!(at_the_floor.course_over_ground_deg, FieldState::Value(359));
    }

    #[test]
    fn payload_of_another_message_type_fails() {
        // A Type 1 has more than the 96 bits of a Type 27. At the
        // floor, and at 8 bits where the payload is below the floor as well.
        for got in [1u8, 26] {
            for total_bits in [SATELLITE_MESSAGE_BITS, 8] {
                let (bits, total) = payload_of_type(got, total_bits);
                assert_eq!(
                    decode_satellite_message(&bits, total),
                    Err(AisError::WrongMessageType { got }),
                    "Type {got} at {total_bits} bits"
                );
            }
        }
    }
}
