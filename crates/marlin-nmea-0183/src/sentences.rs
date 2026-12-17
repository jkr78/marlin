//! Sentence decoders, one for each NMEA 0183 sentence type the crate
//! decodes.
//!
//! Each decoder is a plain public function taking a
//! [`RawSentence`](marlin_nmea_envelope::RawSentence) and returning a
//! typed struct or a [`Nmea0183DecodeError`](crate::Nmea0183DecodeError).
//! A decoder takes a sentence of its own sentence type and no other.
//! Every decoded field that the wire can leave empty or fill with text
//! the decoder cannot read is a [`FieldState`](crate::FieldState); only
//! a sentence of another sentence type or below its field floor is an
//! error.

use marlin_nmea_envelope::RawSentence;

use crate::Nmea0183DecodeError;

mod gga;
mod gll;
mod hdg;
mod hdt;
mod prdid;
mod psxn;
mod rmc;
mod status;
mod tll;
mod ttm;
mod utc_time;
mod vtg;

pub use gga::{decode_gga, GgaData, GgaFixQuality};
pub use gll::{decode_gll, GllData};
pub use hdg::{decode_hdg, HdgData};
pub use hdt::{decode_hdt, HdtData};
pub use prdid::{
    decode_prdid, decode_prdid_pitch_roll_heading, decode_prdid_roll_pitch_heading, PrdidData,
    PrdidDialect, PrdidPitchRollHeading, PrdidRollPitchHeading,
};
pub use psxn::{decode_psxn, ParsePsxnLayoutError, PsxnData, PsxnLayout, PsxnSlot};
pub use rmc::{decode_rmc, RmcData, RmcNavStatus};
pub use status::{DataStatus, TargetStatus};
pub use tll::{decode_tll, TllData};
pub use ttm::{decode_ttm, AcquisitionType, AngleReference, DistanceUnits, TtmData};
pub use utc_time::{ParseUtcDateError, ParseUtcTimeError, UtcDate, UtcTime};
pub use vtg::{decode_vtg, VtgData, VtgMode};

/// Fail a sentence that is not of the sentence type `expected`. Every
/// sentence decoder calls this with the string that
/// [`decode_with`](crate::decode_with) matches to pick it.
fn check_sentence_type(
    raw: &RawSentence<'_>,
    expected: &'static str,
) -> Result<(), Nmea0183DecodeError> {
    if raw.sentence_type == expected {
        return Ok(());
    }
    Err(Nmea0183DecodeError::WrongSentenceType {
        expected,
        got: raw.sentence_type.into(),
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
    use alloc::string::ToString;

    use super::*;
    use crate::testing::{build, parse_raw};
    use crate::Nmea0183Message;

    #[test]
    fn a_sentence_decoder_reports_the_sentence_type_before_the_field_count() {
        // `$GPXXX` has no field, so it is below the floor of every
        // decoder with one, and of another sentence type for each.
        let bytes = build(b"GPXXX");
        let raw = parse_raw(&bytes);
        let layout = PsxnLayout::default();

        let errors = [
            ("GGA", decode_gga(&raw).err()),
            ("GLL", decode_gll(&raw).err()),
            ("HDG", decode_hdg(&raw).err()),
            ("HDT", decode_hdt(&raw).err()),
            ("RMC", decode_rmc(&raw).err()),
            ("TLL", decode_tll(&raw).err()),
            ("TTM", decode_ttm(&raw).err()),
            ("VTG", decode_vtg(&raw).err()),
            ("PSXN", decode_psxn(&raw, &layout).err()),
            (
                "PRDID",
                decode_prdid(&raw, PrdidDialect::PitchRollHeading).err(),
            ),
            ("PRDID", decode_prdid_pitch_roll_heading(&raw).err()),
            ("PRDID", decode_prdid_roll_pitch_heading(&raw).err()),
        ];

        for (expected, error) in errors {
            assert_eq!(
                error,
                Some(Nmea0183DecodeError::WrongSentenceType {
                    expected,
                    got: "XXX".into(),
                })
            );
        }
    }

    #[test]
    fn a_sentence_decoder_compares_the_sentence_type_as_sent() {
        // Lower-case letters are another sentence type to the decoder,
        // as they are to `decode`, which does not pick it for them.
        let bytes = build(b"GPgga,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,");
        let raw = parse_raw(&bytes);

        assert_eq!(
            decode_gga(&raw).err(),
            Some(Nmea0183DecodeError::WrongSentenceType {
                expected: "GGA",
                got: "gga".into(),
            })
        );
        assert!(matches!(
            crate::decode(&raw),
            Ok(Nmea0183Message::Unknown(_))
        ));
    }

    #[test]
    fn a_sentence_decoder_takes_any_talker_and_either_start_delimiter() {
        // `decode` picks the decoder by the sentence type alone, and the
        // decoder reads no more of the address than that.
        let another_talker = build(b"INHDT,123.4,T");
        // The checksum does not cover the start delimiter.
        let mut encapsulation = build(b"GPHDT,123.4,T");
        encapsulation[0] = b'!';

        for bytes in [another_talker, encapsulation] {
            let raw = parse_raw(&bytes);
            assert!(decode_hdt(&raw).is_ok(), "{raw:?}");
        }
    }

    #[test]
    fn the_wrong_sentence_type_message_names_both_sentence_types() {
        let bytes = build(b"GPGGA,123519,4807.038");
        let raw = parse_raw(&bytes);
        let error = decode_hdt(&raw).expect_err("a GGA sentence");

        assert_eq!(error.to_string(), "expected sentence type HDT, got GGA");
    }
}
