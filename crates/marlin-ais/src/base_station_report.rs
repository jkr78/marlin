//! Base station report — AIS message Types 4 and 11.
//!
//! 168-bit payload (ITU-R M.1371-6 §A7-3.2, Table 49). A base station
//! sends Type 4 on a schedule; a mobile station sends Type 11, the UTC
//! and date response, only in answer to a Type 10 inquiry. The two
//! share one layout: a UTC date and time, the position of the station,
//! and one bit of transmission control for the AIS satellite message.
//! The 19-bit `radio_status` is the SOTDMA communication state, as on
//! Types 1 to 3.

use marlin_field::FieldState;

use crate::shared_types::{
    check_floor, check_message_type, read_epfd, sentinel, whole_u16, Partition, DAY, HOUR,
    LATITUDE, LONGITUDE, MINUTE_OR_SECOND, MONTH,
};
use crate::{AisError, BitReader, EpfdType};

/// The floor of Types 4 and 11, which is the length of their layout
/// (ITU-R M.1371-6 §A7-3.2, Table 49).
pub const BASE_STATION_REPORT_BITS: usize = 168;

/// UTC year, 14 bits: 0 not available, 1..=9999 defined, 10000..=16383
/// invalid.
const YEAR: Partition<u16> = Partition {
    not_available: sentinel::YEAR_NOT_AVAILABLE as i64,
    over_range: None,
    defined: 1..=9999,
    scale: whole_u16,
};

/// Transmission control for the AIS satellite message, one bit of
/// Types 4 and 11 (ITU-R M.1371-6 Table 49): what a base station tells
/// the Class A stations in its coverage area about Type 27.
/// Exhaustive: a one-bit field cannot grow.
///
/// The bit was spare before the standard had Type 27, and a station
/// built to such an edition sends zero. It reads as
/// [`Stop`](Self::Stop) whatever it intends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransmissionControl {
    /// 0 — stop transmitting Type 27 inside the coverage area, the
    /// default.
    Stop = 0,
    /// 1 — transmit Type 27 inside the coverage area.
    Request = 1,
}

impl TransmissionControl {
    /// The wire code of this variant. It is the discriminant of the
    /// variant, so a numeric cast gives it too.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// Decoded base station report: the body of a Type 4 and of a Type 11.
///
/// The message type is on the [`AisMessageBody`](crate::AisMessageBody)
/// variant, not in the body: a Type 11 is a mobile station's answer in
/// the layout of a base station's report.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct BaseStationReport {
    /// Maritime Mobile Service Identity of the station that sent the
    /// report.
    pub mmsi: u32,
    /// UTC date and time, one field state per member.
    pub utc_date_time: UtcDateTime,
    /// Position accuracy flag: `true` for DGNSS-corrected fixes.
    pub position_accuracy: bool,
    /// Longitude of the station in signed decimal degrees. Not
    /// available on `181°`; invalid with the raw code on any other code
    /// beyond ±180°.
    pub longitude_deg: FieldState<f64>,
    /// Latitude of the station in signed decimal degrees. Not available
    /// on `91°`; invalid with the raw code on any other code beyond
    /// ±90°.
    pub latitude_deg: FieldState<f64>,
    /// Electronic position-fixing device type. Not available on `0`;
    /// invalid with the raw code on the reserved codes `10` and `11`.
    pub epfd: FieldState<EpfdType>,
    /// Whether the Class A stations in the coverage area of the base
    /// station are to transmit Type 27. Read on a Type 11 too, where
    /// the standard gives the bit no other meaning.
    pub transmission_control: TransmissionControl,
    /// RAIM (Receiver Autonomous Integrity Monitoring) flag.
    pub raim: bool,
    /// Radio status: the 19-bit SOTDMA communication state. The message
    /// has no selector bit.
    pub radio_status: u32,
}

/// UTC date and time of a base station report, one field state per
/// member. Each member is its own wire field with its own not-available
/// code (year, month and day `0`, hour `24`, minute and second `60`); a
/// code the specification leaves undefined (year `10000..=16383`, month
/// `13..=15`, hour `25..=31`, minute and second `61..=63`) is invalid
/// with the raw code.
///
/// The members are not checked against each other: a day the month does
/// not have is a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "six wire fields that fill their 40 bits"
)]
pub struct UtcDateTime {
    /// Year (1..=9999).
    pub year: FieldState<u16>,
    /// Month of year (1..=12).
    pub month: FieldState<u8>,
    /// Day of month (1..=31).
    pub day: FieldState<u8>,
    /// Hour of day (0..=23).
    pub hour: FieldState<u8>,
    /// Minute of hour (0..=59).
    pub minute: FieldState<u8>,
    /// Second of minute (0..=59).
    pub second: FieldState<u8>,
}

/// Decode a Type 4 or Type 11 base station report.
///
/// Bits past 168 are ignored.
///
/// # Errors
///
/// - [`AisError::PayloadTooShort`] if `total_bits < 6`.
/// - [`AisError::WrongMessageType`] if the payload is neither a Type 4
///   nor a Type 11.
/// - [`AisError::PayloadBelowFloor`] if `total_bits < 168`.
pub fn decode_base_station_report(
    bits: &[u8],
    total_bits: usize,
) -> Result<BaseStationReport, AisError> {
    let msg_type = check_message_type(bits, total_bits, &[4, 11])?;
    check_floor(msg_type, total_bits, BASE_STATION_REPORT_BITS)?;
    let mut r = BitReader::new(bits, total_bits);
    r.skip(6); // message type, checked above
    r.skip(2); // repeat indicator
    let mmsi = (r.u(30) & 0xFFFF_FFFF) as u32;
    let utc_date_time = UtcDateTime {
        year: YEAR.read(r.u(14)),
        month: MONTH.read(r.u(4)),
        day: DAY.read(r.u(5)),
        hour: HOUR.read(r.u(5)),
        minute: MINUTE_OR_SECOND.read(r.u(6)),
        second: MINUTE_OR_SECOND.read(r.u(6)),
    };
    let position_accuracy = r.b();
    let longitude_deg = LONGITUDE.read_signed(r.i(28));
    let latitude_deg = LATITUDE.read_signed(r.i(27));
    let epfd = read_epfd(&mut r);
    let transmission_control = if r.b() {
        TransmissionControl::Request
    } else {
        TransmissionControl::Stop
    };
    r.skip(9); // spare
    let raim = r.b();
    let radio_status = (r.u(19) & 0x7_FFFF) as u32;

    Ok(BaseStationReport {
        mmsi,
        utc_date_time,
        position_accuracy,
        longitude_deg,
        latitude_deg,
        epfd,
        transmission_control,
        raim,
        radio_status,
    })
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

    /// Every Table 49 field a test may want to vary.
    struct Fields {
        msg_type: u8,
        mmsi: u32,
        year: u16,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        pos_acc: bool,
        lon_raw: i64,
        lat_raw: i64,
        epfd: u8,
        control: bool,
        spare: u16,
        raim: bool,
        radio: u32,
    }

    impl Default for Fields {
        fn default() -> Self {
            Self {
                msg_type: 4,
                mmsi: 2_000_001,
                year: 2026,
                month: 12,
                day: 31,
                hour: 0,
                minute: 0,
                second: 0,
                pos_acc: false,
                lon_raw: 0,
                lat_raw: 0,
                epfd: 0,
                control: false,
                spare: 0,
                raim: false,
                radio: 0,
            }
        }
    }

    /// Pack `f` into a 168-bit payload (ITU-R M.1371-6 Table 49).
    fn build(f: &Fields) -> (alloc::vec::Vec<u8>, usize) {
        let mut w = BitWriter::new();
        w.u(6, u64::from(f.msg_type));
        w.u(2, 0); // repeat indicator
        w.u(30, u64::from(f.mmsi));
        w.u(14, u64::from(f.year));
        w.u(4, u64::from(f.month));
        w.u(5, u64::from(f.day));
        w.u(5, u64::from(f.hour));
        w.u(6, u64::from(f.minute));
        w.u(6, u64::from(f.second));
        w.b(f.pos_acc);
        w.i(28, f.lon_raw);
        w.i(27, f.lat_raw);
        w.u(4, u64::from(f.epfd));
        w.b(f.control);
        w.u(9, u64::from(f.spare));
        w.b(f.raim);
        w.u(19, u64::from(f.radio));
        w.finish()
    }

    fn decode(f: &Fields) -> BaseStationReport {
        let (bits, total) = build(f);
        decode_base_station_report(&bits, total).unwrap()
    }

    #[test]
    fn year_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, FieldState::Value(1)),
            (9999, FieldState::Value(9999)),
            (10_000, FieldState::Invalid(undefined(10_000))),
            (16_383, FieldState::Invalid(undefined(16_383))),
        ] {
            let msg = decode(&Fields {
                year: raw,
                ..Fields::default()
            });
            assert_eq!(msg.utc_date_time.year, expected, "raw {raw}");
        }
    }

    #[test]
    fn month_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, FieldState::Value(1)),
            (12, FieldState::Value(12)),
            (13, FieldState::Invalid(undefined(13))),
            (15, FieldState::Invalid(undefined(15))),
        ] {
            let msg = decode(&Fields {
                month: raw,
                ..Fields::default()
            });
            assert_eq!(msg.utc_date_time.month, expected, "raw {raw}");
        }
    }

    #[test]
    fn day_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, FieldState::Value(1)),
            (31, FieldState::Value(31)),
        ] {
            let msg = decode(&Fields {
                day: raw,
                ..Fields::default()
            });
            assert_eq!(msg.utc_date_time.day, expected, "raw {raw}");
        }
    }

    #[test]
    fn hour_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(0)),
            (23, FieldState::Value(23)),
            (24, FieldState::NotAvailable),
            (25, FieldState::Invalid(undefined(25))),
            (31, FieldState::Invalid(undefined(31))),
        ] {
            let msg = decode(&Fields {
                hour: raw,
                ..Fields::default()
            });
            assert_eq!(msg.utc_date_time.hour, expected, "raw {raw}");
        }
    }

    #[test]
    fn minute_and_second_rows() {
        for (raw, expected) in [
            (0, FieldState::Value(0)),
            (59, FieldState::Value(59)),
            (60, FieldState::NotAvailable),
            (61, FieldState::Invalid(undefined(61))),
            (63, FieldState::Invalid(undefined(63))),
        ] {
            let msg = decode(&Fields {
                minute: raw,
                ..Fields::default()
            });
            assert_eq!(msg.utc_date_time.minute, expected, "minute raw {raw}");
            assert_eq!(msg.utc_date_time.second, FieldState::Value(0));

            let msg = decode(&Fields {
                second: raw,
                ..Fields::default()
            });
            assert_eq!(msg.utc_date_time.second, expected, "second raw {raw}");
            assert_eq!(msg.utc_date_time.minute, FieldState::Value(0));
        }
    }

    #[test]
    fn position_rows() {
        let msg = decode(&Fields {
            lon_raw: 180 * 600_000,
            lat_raw: -90 * 600_000,
            ..Fields::default()
        });
        assert_eq!(msg.longitude_deg, FieldState::Value(180.0));
        assert_eq!(msg.latitude_deg, FieldState::Value(-90.0));

        let msg = decode(&Fields {
            lon_raw: -180 * 600_000 - 1,
            lat_raw: 90 * 600_000 + 1,
            ..Fields::default()
        });
        assert_eq!(
            msg.longitude_deg,
            FieldState::Invalid(undefined(-180 * 600_000 - 1))
        );
        assert_eq!(
            msg.latitude_deg,
            FieldState::Invalid(undefined(90 * 600_000 + 1))
        );
    }

    #[test]
    fn epfd_rows() {
        for (raw, expected) in [
            (0, FieldState::NotAvailable),
            (1, FieldState::Value(EpfdType::Gps)),
            (9, FieldState::Value(EpfdType::Bds)),
            (10, FieldState::Invalid(undefined(10))),
            (11, FieldState::Invalid(undefined(11))),
            (15, FieldState::Value(EpfdType::InternalGnss)),
        ] {
            let msg = decode(&Fields {
                epfd: raw,
                ..Fields::default()
            });
            assert_eq!(msg.epfd, expected, "raw {raw}");
        }
    }

    #[test]
    fn flags_and_radio_status_are_read_from_their_own_bits() {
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
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert_eq!(msg.radio_status, 0);

        let msg = decode(&Fields {
            radio: 0x4_0001,
            ..Fields::default()
        });
        assert_eq!(msg.radio_status, 0x4_0001);
        assert!(!msg.raim);
    }

    #[test]
    fn transmission_control_reads_stop_on_0_and_request_on_1() {
        let msg = decode(&Fields {
            control: false,
            ..Fields::default()
        });
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert_eq!(msg.transmission_control.code(), 0);

        let msg = decode(&Fields {
            control: true,
            ..Fields::default()
        });
        assert_eq!(msg.transmission_control, TransmissionControl::Request);
        assert_eq!(msg.transmission_control.code(), 1);
    }

    #[test]
    fn spare_bits_are_not_read() {
        // Every spare bit set, between a control bit and a RAIM flag
        // that are both clear.
        let msg = decode(&Fields {
            spare: 0x1FF,
            ..Fields::default()
        });
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert!(!msg.raim);
        assert_eq!(msg, decode(&Fields::default()));
    }

    #[test]
    fn a_type_11_decodes_to_the_body_of_a_type_4() {
        // Every field off its zero, the transmission control bit
        // among them: a Type 11 reads it as a Type 4 does.
        let fields = |msg_type| Fields {
            msg_type,
            hour: 23,
            minute: 58,
            second: 59,
            pos_acc: true,
            lon_raw: -600_000,
            lat_raw: 1_200_000,
            epfd: 1,
            control: true,
            raim: true,
            radio: 0x1_2345,
            ..Fields::default()
        };
        let type_4 = decode(&fields(4));
        let type_11 = decode(&fields(11));
        assert_eq!(type_11, type_4);
        assert_eq!(type_11.transmission_control, TransmissionControl::Request);
    }

    /// Pins the armored form of a Type 11 with the transmission control
    /// bit set, so the Python test
    /// `test_base_station_report_reads_a_set_transmission_control_bit`
    /// (bindings) can decode the same bits without a Python-side bit
    /// packer. No sample of gpsd has the bit set.
    #[test]
    fn request_payload_armors_to_known_string() {
        let (bits, total) = build(&Fields {
            msg_type: 11,
            mmsi: 123_456_789,
            control: true,
            ..Fields::default()
        });
        let armored = b";1mg=5Avc?P000000000000P0000";
        assert_eq!(armor_encode(&bits, total), (armored.to_vec(), 0));
        assert_eq!(crate::armor::decode(armored, 0).unwrap(), (bits, total));
    }

    #[test]
    fn payload_below_the_floor_fails() {
        // The failure names the message type that was sent, not the
        // first of the two the decoder takes.
        for msg_type in [4u8, 11] {
            let (bits, _) = build(&Fields {
                msg_type,
                ..Fields::default()
            });
            assert_eq!(
                decode_base_station_report(&bits, BASE_STATION_REPORT_BITS - 1),
                Err(AisError::PayloadBelowFloor {
                    msg_type,
                    floor_bits: 168,
                    total_bits: 167,
                }),
                "Type {msg_type}"
            );
        }
    }

    #[test]
    fn longer_payload_decodes_to_the_body_of_its_first_bits() {
        // The radio status alternates its bits and the tail is ones: a
        // read that ran into the tail would show.
        let (mut bits, total) = build(&Fields {
            radio: 0x2_AAAA,
            ..Fields::default()
        });
        let at_the_floor = decode_base_station_report(&bits, total).unwrap();
        bits.push(0xFF); // 8 bits past the layout
        let longer = decode_base_station_report(&bits, total + 8).unwrap();
        assert_eq!(longer, at_the_floor);
        assert_eq!(longer.radio_status, 0x2_AAAA);
    }

    #[test]
    fn payload_of_another_message_type_fails() {
        // A Type 1 has the 168 bits of a Type 4. At the floor, and at 8
        // bits where the payload is below the floor as well.
        for got in [1u8, 10] {
            for total_bits in [BASE_STATION_REPORT_BITS, 8] {
                let (bits, total) = payload_of_type(got, total_bits);
                assert_eq!(
                    decode_base_station_report(&bits, total),
                    Err(AisError::WrongMessageType { got }),
                    "Type {got} at {total_bits} bits"
                );
            }
        }
    }

    /// A sentence of the error and corner case tests of gpsd
    /// `test/sample.aivdm` (BSD-2-Clause), its origin not stated: a
    /// Type 4 whose date, time, position and EPFD type are all the
    /// not-available codes.
    #[test]
    fn gpsd_vector_every_field_not_available() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,A,402Fha0000Htt<tSF0l4Q@000d20,0*65");
        let msg = decode_base_station_report(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 2_470_052);
        assert_eq!(
            msg.utc_date_time,
            UtcDateTime {
                year: FieldState::NotAvailable,
                month: FieldState::NotAvailable,
                day: FieldState::NotAvailable,
                hour: FieldState::NotAvailable,
                minute: FieldState::NotAvailable,
                second: FieldState::NotAvailable,
            }
        );
        assert!(!msg.position_accuracy);
        assert_eq!(msg.longitude_deg, FieldState::NotAvailable);
        assert_eq!(msg.latitude_deg, FieldState::NotAvailable);
        assert_eq!(msg.epfd, FieldState::NotAvailable);
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert!(!msg.raim);
        assert_eq!(msg.radio_status, 0x2_C080);
    }

    /// A recorded sentence of gpsd `test/sample.aivdm` (BSD-2-Clause),
    /// the Type 4 of its section "Type 4"; values from its `.chk`
    /// file: 2007-05-14 19:57:39, 76.352362°W 36.883767°N, surveyed
    /// position, radio 0x105DF.
    #[test]
    fn gpsd_vector_type_4() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,A,403OviQuMGCqWrRO9>E6fE700@GO,0*4D");
        let msg = decode_base_station_report(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 3_669_702);
        assert_eq!(
            msg.utc_date_time,
            UtcDateTime {
                year: FieldState::Value(2007),
                month: FieldState::Value(5),
                day: FieldState::Value(14),
                hour: FieldState::Value(19),
                minute: FieldState::Value(57),
                second: FieldState::Value(39),
            }
        );
        assert!(msg.position_accuracy);
        assert!((msg.longitude_deg.value().unwrap() + 76.352_362).abs() < 1e-6);
        assert!((msg.latitude_deg.value().unwrap() - 36.883_767).abs() < 1e-6);
        assert_eq!(msg.epfd, FieldState::Value(EpfdType::Surveyed));
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert!(!msg.raim);
        assert_eq!(msg.radio_status, 0x1_05DF);
    }

    /// A recorded sentence of gpsd `test/sample.aivdm` (BSD-2-Clause),
    /// the Type 11 of its section "Type 11"; values from its `.chk`
    /// file: 2009-05-22 02:22:40, 94.407683°W 28.409117°N, GPS, radio
    /// 0. The line of gpsd has receiver fields after its checksum,
    /// which are left out here.
    #[test]
    fn gpsd_vector_type_11() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,B,;4R33:1uUK2F`q?mOt@@GoQ00000,0*5D");
        let msg = decode_base_station_report(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 304_137_000);
        assert_eq!(
            msg.utc_date_time,
            UtcDateTime {
                year: FieldState::Value(2009),
                month: FieldState::Value(5),
                day: FieldState::Value(22),
                hour: FieldState::Value(2),
                minute: FieldState::Value(22),
                second: FieldState::Value(40),
            }
        );
        assert!(msg.position_accuracy);
        assert!((msg.longitude_deg.value().unwrap() + 94.407_683).abs() < 1e-6);
        assert!((msg.latitude_deg.value().unwrap() - 28.409_117).abs() < 1e-6);
        assert_eq!(msg.epfd, FieldState::Value(EpfdType::Gps));
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert!(!msg.raim);
        assert_eq!(msg.radio_status, 0);
    }

    /// A sentence of the error and corner case tests of gpsd
    /// `test/sample.aivdm` (BSD-2-Clause), its origin not stated: a
    /// Type 4 with a date and no time of day, 2012-06-01 at
    /// 8.385217°W 43.369013°N.
    #[test]
    fn gpsd_vector_date_without_a_time() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,B,4028n@iuiPpttwIWI<Hl>8700PS:,0*60");
        let msg = decode_base_station_report(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 2_242_115);
        assert_eq!(
            msg.utc_date_time,
            UtcDateTime {
                year: FieldState::Value(2012),
                month: FieldState::Value(6),
                day: FieldState::Value(1),
                hour: FieldState::NotAvailable,
                minute: FieldState::NotAvailable,
                second: FieldState::NotAvailable,
            }
        );
        assert!(msg.position_accuracy);
        assert!((msg.longitude_deg.value().unwrap() + 8.385_217).abs() < 1e-6);
        assert!((msg.latitude_deg.value().unwrap() - 43.369_013).abs() < 1e-6);
        assert_eq!(msg.epfd, FieldState::Value(EpfdType::Surveyed));
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert!(!msg.raim);
        assert_eq!(msg.radio_status, 0x2_08CA);
    }

    /// A sentence of the error and corner case tests of gpsd
    /// `test/sample.aivdm` (BSD-2-Clause), its origin not stated: a
    /// Type 4 with a year and a position outside their ranges, a month
    /// that is not available beside a day that is a value, and spare
    /// bits that are not zero (raw code 384).
    #[test]
    fn gpsd_vector_invalid_year_and_position() {
        let (bits, total) = sentence_bits(b"!AIVDM,1,1,,B,4>O7m7Iu@<9qUfbtm`vSnwvH20S8,0*46");
        let msg = decode_base_station_report(&bits, total).unwrap();
        assert_eq!(msg.mmsi, 972_158_237);
        assert_eq!(
            msg.utc_date_time,
            UtcDateTime {
                year: FieldState::Invalid(undefined(10_196)),
                month: FieldState::NotAvailable,
                day: FieldState::Value(24),
                hour: FieldState::Value(9),
                minute: FieldState::Value(57),
                second: FieldState::Value(37),
            }
        );
        assert!(msg.position_accuracy);
        assert_eq!(
            msg.longitude_deg,
            FieldState::Invalid(undefined(123_070_132))
        );
        assert_eq!(msg.latitude_deg, FieldState::Invalid(undefined(65_599_231)));
        assert_eq!(
            msg.epfd,
            FieldState::Value(EpfdType::TerrestrialRadioNavigation)
        );
        assert_eq!(msg.transmission_control, TransmissionControl::Stop);
        assert!(msg.raim);
        assert_eq!(msg.radio_status, 0x8C8);
    }
}
