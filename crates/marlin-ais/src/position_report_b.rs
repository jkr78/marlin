//! Class B CS position report — AIS message Type 18.
//!
//! 168-bit payload (ITU-R M.1371-6 §A7-3.16, Table 68). Similar shape to
//! Types 1/2/3 but tailored for Class B transponders (smaller
//! vessels, voluntary carriage) — omits `navigation_status` and
//! `rate_of_turn`, adds Class-B-specific capability flags. The position,
//! speed, course, heading and timestamp fields carry the same field
//! states as on Types 1/2/3.

use marlin_field::FieldState;

use crate::shared_types::{
    check_floor, check_message_type, read_transmit_power, timestamp, COURSE_OVER_GROUND, LATITUDE,
    LONGITUDE, SPEED_OVER_GROUND, TRUE_HEADING,
};
use crate::{AisError, BitReader, Timestamp, TransmitPower};

/// Minimum valid payload size for Type 18 (ITU-R M.1371-6
/// §A7-3.16, Table 68).
pub const POSITION_REPORT_B_BITS: usize = 168;

/// Decoded Class B position report.
///
/// Note: `navigation_status` and `rate_of_turn` are **not** present on
/// Class B — the hardware isn't required to track those quantities.
/// The capability flags (`class_b_*`) report what the Class B
/// transponder's firmware supports.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
#[allow(clippy::struct_excessive_bools)] // flags are the wire-format reality
pub struct PositionReportB {
    /// Maritime Mobile Service Identity.
    pub mmsi: u32,
    /// Speed over ground in knots. Not available on `1023`;
    /// `AtLeast(102.2)` on the over-range code `1022`.
    pub speed_over_ground_kn: FieldState<f64>,
    /// Position accuracy flag: `true` for DGNSS-corrected fixes.
    pub position_accuracy: bool,
    /// Longitude in signed decimal degrees. Not available on `181°`;
    /// invalid with the raw code on any other code beyond ±180°.
    pub longitude_deg: FieldState<f64>,
    /// Latitude in signed decimal degrees. Not available on `91°`;
    /// invalid with the raw code on any other code beyond ±90°.
    pub latitude_deg: FieldState<f64>,
    /// Course over ground in degrees. Not available on `3600`; invalid
    /// on `3601..=4095`.
    pub course_over_ground_deg: FieldState<f64>,
    /// True heading in degrees (0..=359). Not available on `511`;
    /// invalid on `360..=510`.
    pub true_heading_deg: FieldState<u16>,
    /// Second of the UTC minute of the position fix, or a
    /// positioning-system status (codes 61..=63). Not available on `60`.
    pub timestamp: FieldState<Timestamp>,
    /// Transmit power (bit 139). A station built before edition 6
    /// sends a spare bit here, which reads as `High`.
    pub transmit_power: TransmitPower,
    /// Class B carrier-sense flag: `false` = Class B SOTDMA,
    /// `true` = Class B Carrier Sense.
    pub class_b_cs_flag: bool,
    /// Class B unit has a visual display.
    pub class_b_display_flag: bool,
    /// Class B unit is capable of accepting DSC (Digital Selective
    /// Calling). Edition 6 marks the flag "not for future use".
    pub class_b_dsc_flag: bool,
    /// Class B unit supports the full marine-band set.
    pub class_b_band_flag: bool,
    /// Class B unit accepts Message 22 channel management.
    pub class_b_message22_flag: bool,
    /// Assigned-mode flag (base station assigned this unit a schedule).
    pub assigned_flag: bool,
    /// RAIM (Receiver Autonomous Integrity Monitoring) flag.
    pub raim: bool,
    /// Radio status field — 20 bits (one wider than the Class A variant).
    pub radio_status: u32,
}

/// Decode a Type 18 Class B position report.
///
/// Bits past 168 are ignored.
///
/// # Errors
///
/// - [`AisError::PayloadTooShort`] if `total_bits < 6`.
/// - [`AisError::WrongMessageType`] if the payload is not a Type 18.
/// - [`AisError::PayloadBelowFloor`] if `total_bits < 168`.
pub fn decode_position_report_b(
    bits: &[u8],
    total_bits: usize,
) -> Result<PositionReportB, AisError> {
    let msg_type = check_message_type(bits, total_bits, &[18])?;
    check_floor(msg_type, total_bits, POSITION_REPORT_B_BITS)?;
    let mut r = BitReader::new(bits, total_bits);
    r.skip(6); // message type, checked above
    r.skip(2); // repeat indicator
    let mmsi = (r.u(30) & 0xFFFF_FFFF) as u32;
    r.skip(8); // spare

    let speed_over_ground_kn = SPEED_OVER_GROUND.read(r.u(10));
    let position_accuracy = r.b();
    let longitude_deg = LONGITUDE.read_signed(r.i(28));
    let latitude_deg = LATITUDE.read_signed(r.i(27));
    let course_over_ground_deg = COURSE_OVER_GROUND.read(r.u(12));
    let true_heading_deg = TRUE_HEADING.read(r.u(9));
    let timestamp = timestamp(r.u(6));
    let transmit_power = read_transmit_power(&mut r);
    r.skip(1); // spare
    let class_b_cs_flag = r.b();
    let class_b_display_flag = r.b();
    let class_b_dsc_flag = r.b();
    let class_b_band_flag = r.b();
    let class_b_message22_flag = r.b();
    let assigned_flag = r.b();
    let raim = r.b();
    let radio_status = (r.u(20) & 0xFFFFF) as u32;

    Ok(PositionReportB {
        mmsi,
        speed_over_ground_kn,
        position_accuracy,
        longitude_deg,
        latitude_deg,
        course_over_ground_deg,
        true_heading_deg,
        timestamp,
        transmit_power,
        class_b_cs_flag,
        class_b_display_flag,
        class_b_dsc_flag,
        class_b_band_flag,
        class_b_message22_flag,
        assigned_flag,
        raim,
        radio_status,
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
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
mod tests {
    use super::*;
    use crate::shared_types::sentinel;
    use crate::testing::{armor_encode, payload_of_type, undefined, BitWriter};
    use crate::PositioningStatus;

    /// Every Table 68 field a test may want to vary, and the spare bit
    /// after the transmit power. The 8 spare bits are zero; `flags`
    /// is cs, display, dsc, band, msg22, assigned, raim.
    struct Fields {
        mmsi: u32,
        sog: u16,
        pos_acc: bool,
        lon_raw: i32,
        lat_raw: i32,
        cog: u16,
        heading: u16,
        timestamp: u8,
        low_power: bool,
        spare: bool,
        flags: [bool; 7],
        radio: u32,
    }

    impl Default for Fields {
        fn default() -> Self {
            Self {
                mmsi: 1,
                sog: 0,
                pos_acc: false,
                lon_raw: 0,
                lat_raw: 0,
                cog: 0,
                heading: 0,
                timestamp: 0,
                low_power: false,
                spare: false,
                flags: [false; 7],
                radio: 0,
            }
        }
    }

    /// Pack `f` into a 168-bit Type 18 payload (Table 68).
    fn build_prb(f: &Fields) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, 18); // msg_type = 18
        w.u(2, 0);
        w.u(30, u64::from(f.mmsi));
        w.u(8, 0); // spare
        w.u(10, u64::from(f.sog));
        w.b(f.pos_acc);
        w.i(28, i64::from(f.lon_raw));
        w.i(27, i64::from(f.lat_raw));
        w.u(12, u64::from(f.cog));
        w.u(9, u64::from(f.heading));
        w.u(6, u64::from(f.timestamp));
        w.b(f.low_power);
        w.b(f.spare);
        for flag in f.flags {
            w.b(flag);
        }
        w.u(20, u64::from(f.radio));
        w.finish()
    }

    fn decode(f: &Fields) -> PositionReportB {
        let (bits, total) = build_prb(f);
        decode_position_report_b(&bits, total).unwrap()
    }

    #[test]
    fn decodes_happy_path_with_flags() {
        let msg = decode(&Fields {
            mmsi: 367_036_850,
            sog: 150,           // SOG = 15.0 kn
            pos_acc: true,      // pos acc
            lon_raw: 6_600_000, // 11°E
            lat_raw: 2_880_000, // 4.8°N
            cog: 900,           // COG = 90.0°
            heading: 90,        // heading 90°
            timestamp: 30,
            low_power: false,
            spare: false,
            flags: [true, true, false, true, false, false, true],
            radio: 0xA_BCDE,
        });
        assert_eq!(msg.mmsi, 367_036_850);
        assert!((msg.speed_over_ground_kn.value().unwrap() - 15.0).abs() < 1e-4);
        assert!(msg.position_accuracy);
        assert!((msg.longitude_deg.value().unwrap() - 11.0).abs() < 1e-4);
        assert!((msg.latitude_deg.value().unwrap() - 4.8).abs() < 1e-4);
        assert!((msg.course_over_ground_deg.value().unwrap() - 90.0).abs() < 1e-4);
        assert_eq!(msg.true_heading_deg, FieldState::Value(90));
        assert_eq!(msg.timestamp, FieldState::Value(Timestamp::Second(30)));
        assert_eq!(msg.transmit_power, TransmitPower::High);
        assert!(msg.class_b_cs_flag);
        assert!(msg.class_b_display_flag);
        assert!(!msg.class_b_dsc_flag);
        assert!(msg.class_b_band_flag);
        assert!(!msg.class_b_message22_flag);
        assert!(!msg.assigned_flag);
        assert!(msg.raim);
        assert_eq!(msg.radio_status, 0xA_BCDE);
    }

    /// Pins the armored form of a Type 18 payload with low transmit
    /// power, so the Python unit test
    /// `test_position_report_b_low_transmit_power` (bindings) can decode
    /// the same bits without a Python-side bit packer.
    #[test]
    fn low_power_payload_armors_to_known_string() {
        let (bits, total) = build_prb(&Fields {
            mmsi: 123_456_789,
            low_power: true,
            ..Fields::default()
        });
        let armored = b"B1mg=5@0000000000000000@0000";
        assert_eq!(armor_encode(&bits, total), (armored.to_vec(), 0));
        assert_eq!(crate::armor::decode(armored, 0).unwrap(), (bits, total));
    }

    #[test]
    fn transmit_power_is_the_bit_before_the_spare_bit() {
        let low = decode(&Fields {
            low_power: true,
            ..Fields::default()
        });
        assert_eq!(low.transmit_power, TransmitPower::Low);
        assert!(!low.class_b_cs_flag);

        // The spare bit and the carrier-sense flag follow it on the wire.
        let high = decode(&Fields {
            spare: true,
            flags: [true, false, false, false, false, false, false],
            ..Fields::default()
        });
        assert_eq!(high.transmit_power, TransmitPower::High);
        assert!(high.class_b_cs_flag);
    }

    #[test]
    fn every_not_available_code_decodes_to_not_available() {
        let msg = decode(&Fields {
            sog: sentinel::SOG_NOT_AVAILABLE,
            lon_raw: sentinel::LON_NOT_AVAILABLE as i32,
            lat_raw: sentinel::LAT_NOT_AVAILABLE as i32,
            cog: sentinel::COG_NOT_AVAILABLE,
            heading: sentinel::HEADING_NOT_AVAILABLE,
            timestamp: sentinel::TIMESTAMP_NOT_AVAILABLE,
            ..Fields::default()
        });
        assert_eq!(msg.speed_over_ground_kn, FieldState::NotAvailable);
        assert_eq!(msg.longitude_deg, FieldState::NotAvailable);
        assert_eq!(msg.latitude_deg, FieldState::NotAvailable);
        assert_eq!(msg.course_over_ground_deg, FieldState::NotAvailable);
        assert_eq!(msg.true_heading_deg, FieldState::NotAvailable);
        assert_eq!(msg.timestamp, FieldState::NotAvailable);
    }

    #[test]
    fn speed_over_ground_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(0.0)),
            (1021, FieldState::Value(102.1)),
            (sentinel::SOG_OVER_RANGE, FieldState::AtLeast(102.2)),
            (sentinel::SOG_NOT_AVAILABLE, FieldState::NotAvailable),
        ] {
            let msg = decode(&Fields {
                sog: raw,
                ..Fields::default()
            });
            match (msg.speed_over_ground_kn, expected) {
                (FieldState::Value(got), FieldState::Value(want))
                | (FieldState::AtLeast(got), FieldState::AtLeast(want)) => {
                    assert!((got - want).abs() < 1e-4, "raw {raw}");
                }
                (got, want) => assert_eq!(got, want, "raw {raw}"),
            }
        }
    }

    #[test]
    fn longitude_and_latitude_rows() {
        let east = 180 * 600_000;
        for (raw, expected) in [
            (east, FieldState::Value(180.0)),
            (-east, FieldState::Value(-180.0)),
            (
                east + 1,
                FieldState::Invalid(undefined(i64::from(east) + 1)),
            ),
            (sentinel::LON_NOT_AVAILABLE as i32, FieldState::NotAvailable),
        ] {
            let msg = decode(&Fields {
                lon_raw: raw,
                ..Fields::default()
            });
            assert_eq!(msg.longitude_deg, expected, "lon raw {raw}");
        }
        let north = 90 * 600_000;
        for (raw, expected) in [
            (north, FieldState::Value(90.0)),
            (-north, FieldState::Value(-90.0)),
            (
                -north - 1,
                FieldState::Invalid(undefined(-i64::from(north) - 1)),
            ),
            (sentinel::LAT_NOT_AVAILABLE as i32, FieldState::NotAvailable),
        ] {
            let msg = decode(&Fields {
                lat_raw: raw,
                ..Fields::default()
            });
            assert_eq!(msg.latitude_deg, expected, "lat raw {raw}");
        }
    }

    #[test]
    fn course_and_heading_rows() {
        for (raw, expected) in [
            (3599, FieldState::Value(359.9)),
            (sentinel::COG_NOT_AVAILABLE, FieldState::NotAvailable),
            (3601, FieldState::Invalid(undefined(3601))),
        ] {
            let msg = decode(&Fields {
                cog: raw,
                ..Fields::default()
            });
            match (msg.course_over_ground_deg, expected) {
                (FieldState::Value(got), FieldState::Value(want)) => {
                    assert!((got - want).abs() < 1e-4, "cog raw {raw}");
                }
                (got, want) => assert_eq!(got, want, "cog raw {raw}"),
            }
        }
        for (raw, expected) in [
            (0, FieldState::Value(0)),
            (359, FieldState::Value(359)),
            (360, FieldState::Invalid(undefined(360))),
            (510, FieldState::Invalid(undefined(510))),
            (sentinel::HEADING_NOT_AVAILABLE, FieldState::NotAvailable),
        ] {
            let msg = decode(&Fields {
                heading: raw,
                ..Fields::default()
            });
            assert_eq!(msg.true_heading_deg, expected, "heading raw {raw}");
        }
    }

    #[test]
    fn timestamp_rows() {
        for (raw, expected) in [
            (59, FieldState::Value(Timestamp::Second(59))),
            (sentinel::TIMESTAMP_NOT_AVAILABLE, FieldState::NotAvailable),
            (
                sentinel::TIMESTAMP_INOPERATIVE,
                FieldState::Value(Timestamp::PositioningStatus(PositioningStatus::Inoperative)),
            ),
        ] {
            let msg = decode(&Fields {
                timestamp: raw,
                ..Fields::default()
            });
            assert_eq!(msg.timestamp, expected, "raw {raw}");
        }
    }

    #[test]
    fn payload_below_the_floor_fails() {
        // Well below the floor, and one bit below it.
        for total_bits in [80, 167] {
            let (bits, total) = payload_of_type(18, total_bits);
            assert_eq!(
                decode_position_report_b(&bits, total),
                Err(AisError::PayloadBelowFloor {
                    msg_type: 18,
                    floor_bits: 168,
                    total_bits,
                }),
                "{total_bits} bits"
            );
        }
    }

    #[test]
    fn longer_payload_decodes_to_the_body_of_its_first_bits() {
        // The radio status alternates its bits and the tail is ones: a
        // read that ran into the tail would show.
        let (mut bits, total) = build_prb(&Fields {
            radio: 0xA_AAAA,
            ..Fields::default()
        });
        let at_the_floor = decode_position_report_b(&bits, total).unwrap();
        bits.push(0xFF); // 8 bits past the layout
        let longer = decode_position_report_b(&bits, total + 8).unwrap();
        assert_eq!(longer, at_the_floor);
        assert_eq!(longer.radio_status, 0xA_AAAA);
    }

    #[test]
    fn payload_of_another_message_type_fails() {
        // A Type 1 has the 168 bits of a Type 18. At the floor, and at 8
        // bits where the payload is below the floor as well.
        for got in [1u8, 19] {
            for total_bits in [POSITION_REPORT_B_BITS, 8] {
                let (bits, total) = payload_of_type(got, total_bits);
                assert_eq!(
                    decode_position_report_b(&bits, total),
                    Err(AisError::WrongMessageType { got }),
                    "Type {got} at {total_bits} bits"
                );
            }
        }
    }

    #[test]
    fn payload_too_short_to_hold_the_message_type_is_too_short() {
        // Five bits of a Type 1. Read as six they would give a message
        // type nobody sent.
        let (bits, _) = payload_of_type(1, 6);
        assert_eq!(
            decode_position_report_b(&bits, 5),
            Err(AisError::PayloadTooShort)
        );
        assert_eq!(
            decode_position_report_b(&bits, 6),
            Err(AisError::WrongMessageType { got: 1 })
        );
    }
}
