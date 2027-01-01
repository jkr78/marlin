//! VTG — Course Over Ground and Ground Speed.
//!
//! The sentence has a pre-NMEA-2.3 form with 8 fields (two courses,
//! true and magnetic, and two speeds, in knots and in km/h, each
//! followed by a defined field with its letter) and a
//! NMEA-2.3+ form that adds a 9th field — the mode indicator. This
//! decoder accepts both: the mode is not available for pre-2.3
//! sentences *and* for sentences where the mode field is present but
//! empty.

use marlin_field::FieldState;
use marlin_nmea_envelope::RawSentence;

use crate::util::{angle_360, code, number, optional, with_defined_field};
use crate::Nmea0183DecodeError;

/// Decoded fields of a `$__VTG` sentence.
///
/// The talker is preserved rather than dispatched on —
/// `$GPVTG`, `$GNVTG`, `$INVTG` all decode to `VtgData` with different
/// [`talker`](Self::talker) values.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct VtgData {
    /// Two-byte talker (e.g. `Some(*b"GP")`). `None` would only
    /// appear for proprietary sentences — VTG is never proprietary —
    /// but the field is `Option` to match
    /// [`RawSentence::talker`]'s shape.
    pub talker: Option<[u8; 2]>,
    /// Course over ground, true, in degrees from 0 to 360 with both ends
    /// included. A number outside that range is invalid, and so is a
    /// number with anything but `T` or `t` in the defined field after
    /// it, with the byte of another letter as its raw code.
    pub course_true_deg: FieldState<f64>,
    /// Course over ground, magnetic, in degrees from 0 to 360 with both
    /// ends included. A number outside that range is invalid, and so is
    /// a number with anything but `M` or `m` in the defined field after
    /// it, with the byte of another letter as its raw code. Not
    /// available when the sender has no compass sensor.
    pub course_magnetic_deg: FieldState<f64>,
    /// Speed over ground in knots. A number with anything but `N` or
    /// `n` in the defined field after it is invalid, with the byte of
    /// another letter as its raw code.
    pub speed_kn: FieldState<f64>,
    /// Speed over ground in kilometers per hour. A number with anything
    /// but `K` or `k` in the defined field after it is invalid, with the
    /// byte of another letter as its raw code.
    pub speed_kmh: FieldState<f64>,
    /// Mode indicator (NMEA 2.3+). Not available if the sentence
    /// predates 2.3 (fewer than 9 fields) or if the field is present but
    /// empty.
    pub mode: FieldState<VtgMode>,
}

/// NMEA 2.3+ mode indicator — 9th field of VTG.
///
/// Describes how the reported fix was obtained. Safety-critical
/// consumers often check this field and reject `NotValid` or
/// `Estimated` modes before acting on the speed/course values. An
/// unnamed byte decodes to the invalid field state with the byte as its
/// raw code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum VtgMode {
    /// `A` — Autonomous fix.
    Autonomous,
    /// `D` — Differential fix (DGPS).
    Differential,
    /// `E` — Estimated (dead-reckoning).
    Estimated,
    /// `N` — Data not valid.
    NotValid,
    /// `M` — Manual input.
    Manual,
    /// `S` — Simulator mode.
    Simulator,
}

impl VtgMode {
    pub(crate) fn from_byte(b: u8) -> Option<Self> {
        match b {
            b'A' | b'a' => Some(Self::Autonomous),
            b'D' | b'd' => Some(Self::Differential),
            b'E' | b'e' => Some(Self::Estimated),
            b'N' | b'n' => Some(Self::NotValid),
            b'M' | b'm' => Some(Self::Manual),
            b'S' | b's' => Some(Self::Simulator),
            _ => None,
        }
    }
}

/// VTG has at least 8 fields in pre-NMEA-2.3 form:
///
/// ```text
/// 0 : Course over ground, true     (degrees)
/// 1 : Defined field                (`T`)
/// 2 : Course over ground, magnetic (degrees)
/// 3 : Defined field                (`M`)
/// 4 : Speed over ground            (knots)
/// 5 : Defined field                (`N`)
/// 6 : Speed over ground            (km/h)
/// 7 : Defined field                (`K`)
/// 8 : Mode indicator (NMEA 2.3+)   (A/D/E/N/M/S)   — optional
/// ```
///
/// Each defined field qualifies the number before it and no other: a
/// number is a value only beside its own letter, and the decoder does
/// not follow letters that stand in another order. A sender with no
/// number writes the letter all the same, or leaves both fields empty.
const VTG_MIN_FIELDS: usize = 8;

/// Decode a VTG sentence into typed fields.
///
/// # Errors
///
/// - [`Nmea0183DecodeError::WrongSentenceType`] if the sentence type is
///   not `VTG`.
/// - [`Nmea0183DecodeError::NotEnoughFields`] if the payload has fewer than 8
///   fields.
#[allow(clippy::indexing_slicing)] // field count validated above
pub fn decode_vtg(raw: &RawSentence<'_>) -> Result<VtgData, Nmea0183DecodeError> {
    super::check_sentence_type(raw, "VTG")?;
    let f = raw.fields.as_slice();
    if f.len() < VTG_MIN_FIELDS {
        return Err(Nmea0183DecodeError::NotEnoughFields {
            expected: VTG_MIN_FIELDS,
            got: f.len(),
        });
    }

    Ok(VtgData {
        talker: raw.talker,
        course_true_deg: with_defined_field(f[0], f[1], b'T', angle_360),
        course_magnetic_deg: with_defined_field(f[2], f[3], b'M', angle_360),
        speed_kn: with_defined_field(f[4], f[5], b'N', number),
        speed_kmh: with_defined_field(f[6], f[7], b'K', number),
        // Mode indicator (NMEA 2.3+) — may be missing entirely or empty.
        mode: code(optional(f, 8), VtgMode::from_byte),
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
    use marlin_field::{Invalid, RawCode};

    use super::*;
    use crate::testing::{build, parse_raw, undefined, unparsable};

    fn decode(body: &[u8]) -> VtgData {
        let bytes = build(body);
        let raw = parse_raw(&bytes);
        decode_vtg(&raw).expect("parse")
    }

    // -----------------------------------------------------------------
    // Happy path — NMEA 2.3+ full sentence
    // -----------------------------------------------------------------

    #[test]
    fn decode_vtg_full_with_mode() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,A");

        assert_eq!(vtg.talker, Some(*b"GP"));
        assert!((vtg.course_true_deg.value().unwrap() - 54.7).abs() < 0.01);
        assert!((vtg.course_magnetic_deg.value().unwrap() - 34.4).abs() < 0.01);
        assert!((vtg.speed_kn.value().unwrap() - 5.5).abs() < 0.01);
        assert!((vtg.speed_kmh.value().unwrap() - 10.2).abs() < 0.01);
        assert_eq!(vtg.mode, FieldState::Value(VtgMode::Autonomous));
    }

    #[test]
    fn decode_vtg_true_course_beyond_360_is_invalid() {
        let vtg = decode(b"GPVTG,999,T,034.4,M,005.5,N,010.2,K,A");
        assert_eq!(vtg.course_true_deg, unparsable());
        assert_eq!(vtg.course_magnetic_deg, FieldState::Value(34.4));
    }

    #[test]
    fn decode_vtg_magnetic_course_beyond_360_is_invalid() {
        let vtg = decode(b"GPVTG,054.7,T,999,M,005.5,N,010.2,K,A");
        assert_eq!(vtg.course_magnetic_deg, unparsable());
        assert_eq!(vtg.course_true_deg, FieldState::Value(54.7));
    }

    #[test]
    fn decode_vtg_course_of_360_is_a_value() {
        // A line of `DGPS-VTG_20170428-000000.Raw` in NCEI Accession
        // 0163984, a capture of the NOAA Ship Okeanos Explorer on cruise
        // EX1705. The sentence follows the date and time that the ship's
        // logger writes on each line. CC0-1.0, by the NCEI record of the
        // cruise, `gov.noaa.ncei.oer:EX1705_COLLECTION`. The capture has
        // 360.0 beside 359.9 and 0.0.
        let raw = parse_raw(b"$GPVTG,360.0,T,348.2,M,10.2,N,18.9,K,D*2D");
        let vtg = decode_vtg(&raw).expect("parse");
        assert_eq!(vtg.course_true_deg, FieldState::Value(360.0));
    }

    // -----------------------------------------------------------------
    // Pre-NMEA-2.3 form (no mode indicator field)
    // -----------------------------------------------------------------

    #[test]
    fn decode_vtg_pre_nmea_2_3_mode_is_not_available() {
        // Exactly 8 fields — no 9th mode indicator at all.
        let bytes = build(b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,K");
        let raw = parse_raw(&bytes);
        assert_eq!(raw.fields.len(), 8, "fixture sanity: pre-2.3 has 8 fields");

        let vtg = decode_vtg(&raw).expect("parse");
        assert_eq!(vtg.mode, FieldState::NotAvailable);
        assert!((vtg.speed_kn.value().unwrap() - 5.5).abs() < 0.01);
    }

    #[test]
    fn decode_vtg_empty_mode_field_is_not_available() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,");
        assert_eq!(vtg.mode, FieldState::NotAvailable);
    }

    // -----------------------------------------------------------------
    // All numeric fields empty (no fix / no compass)
    // -----------------------------------------------------------------

    #[test]
    fn decode_vtg_all_empty_numeric_fields_are_not_available() {
        let vtg = decode(b"GPVTG,,T,,M,,N,,K,N");
        assert_eq!(vtg.course_true_deg, FieldState::NotAvailable);
        assert_eq!(vtg.course_magnetic_deg, FieldState::NotAvailable);
        assert_eq!(vtg.speed_kn, FieldState::NotAvailable);
        assert_eq!(vtg.speed_kmh, FieldState::NotAvailable);
        assert_eq!(vtg.mode, FieldState::Value(VtgMode::NotValid));
    }

    #[test]
    fn decode_vtg_every_unreadable_field_is_invalid() {
        let vtg = decode(b"GPVTG,x,T,x,M,x,N,x,K,AD");
        assert_eq!(vtg.course_true_deg, unparsable());
        assert_eq!(vtg.course_magnetic_deg, unparsable());
        assert_eq!(vtg.speed_kn, unparsable());
        assert_eq!(vtg.speed_kmh, unparsable());
        assert_eq!(vtg.mode, unparsable());
    }

    #[test]
    fn decode_vtg_receiver_without_compass_has_no_magnetic_course() {
        let vtg = decode(b"GPVTG,054.7,T,,M,005.5,N,010.2,K,A");
        assert!(vtg.course_true_deg.value().is_some());
        assert_eq!(vtg.course_magnetic_deg, FieldState::NotAvailable);
        assert!(vtg.speed_kn.value().is_some());
    }

    // -----------------------------------------------------------------
    // The defined fields: `T`, `M`, `N` and `K`, each after its number
    // -----------------------------------------------------------------

    #[test]
    fn decode_vtg_true_course_beside_another_letter_is_invalid_alone() {
        let vtg = decode(b"GPVTG,054.7,X,034.4,M,005.5,N,010.2,K,A");
        assert_eq!(vtg.course_true_deg, undefined(b'X'));
        assert_eq!(vtg.course_magnetic_deg, FieldState::Value(34.4));
        assert_eq!(vtg.speed_kn, FieldState::Value(5.5));
        assert_eq!(vtg.speed_kmh, FieldState::Value(10.2));
    }

    #[test]
    fn decode_vtg_magnetic_course_beside_another_letter_is_invalid_alone() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,X,005.5,N,010.2,K,A");
        assert_eq!(vtg.course_true_deg, FieldState::Value(54.7));
        assert_eq!(vtg.course_magnetic_deg, undefined(b'X'));
        assert_eq!(vtg.speed_kn, FieldState::Value(5.5));
        assert_eq!(vtg.speed_kmh, FieldState::Value(10.2));
    }

    #[test]
    fn decode_vtg_speed_in_knots_beside_another_letter_is_invalid_alone() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,005.5,X,010.2,K,A");
        assert_eq!(vtg.course_true_deg, FieldState::Value(54.7));
        assert_eq!(vtg.course_magnetic_deg, FieldState::Value(34.4));
        assert_eq!(vtg.speed_kn, undefined(b'X'));
        assert_eq!(vtg.speed_kmh, FieldState::Value(10.2));
    }

    #[test]
    fn decode_vtg_speed_in_kmh_beside_another_letter_is_invalid_alone() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,X,A");
        assert_eq!(vtg.course_true_deg, FieldState::Value(54.7));
        assert_eq!(vtg.course_magnetic_deg, FieldState::Value(34.4));
        assert_eq!(vtg.speed_kn, FieldState::Value(5.5));
        assert_eq!(vtg.speed_kmh, undefined(b'X'));
    }

    #[test]
    fn decode_vtg_swapped_course_letters_make_both_courses_invalid() {
        // The decoder does not follow the letters: the standard defines
        // no VTG with the magnetic course first.
        let vtg = decode(b"GPVTG,034.4,M,054.7,T,005.5,N,010.2,K,A");
        assert_eq!(vtg.course_true_deg, undefined(b'M'));
        assert_eq!(vtg.course_magnetic_deg, undefined(b'T'));
        assert_eq!(vtg.speed_kn, FieldState::Value(5.5));
    }

    #[test]
    fn decode_vtg_swapped_speed_letters_make_both_speeds_invalid() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,010.2,K,005.5,N,A");
        assert_eq!(vtg.speed_kn, undefined(b'K'));
        assert_eq!(vtg.speed_kmh, undefined(b'N'));
        assert_eq!(vtg.course_true_deg, FieldState::Value(54.7));
    }

    #[test]
    fn decode_vtg_number_beside_an_empty_defined_field_is_invalid() {
        let vtg = decode(b"GPVTG,054.7,,034.4,,005.5,,010.2,,A");
        assert_eq!(vtg.course_true_deg, unparsable());
        assert_eq!(vtg.course_magnetic_deg, unparsable());
        assert_eq!(vtg.speed_kn, unparsable());
        assert_eq!(vtg.speed_kmh, unparsable());
        assert_eq!(vtg.mode, FieldState::Value(VtgMode::Autonomous));
    }

    #[test]
    fn decode_vtg_number_beside_a_letter_of_two_bytes_is_invalid_without_a_code() {
        let vtg = decode(b"GPVTG,054.7,TT,034.4,M,005.5,N,010.2,K,A");
        assert_eq!(vtg.course_true_deg, unparsable());
        assert_eq!(vtg.course_magnetic_deg, FieldState::Value(34.4));
    }

    #[test]
    fn decode_vtg_lowercase_letters_are_accepted() {
        let vtg = decode(b"GPVTG,054.7,t,034.4,m,005.5,n,010.2,k,A");
        assert_eq!(vtg.course_true_deg, FieldState::Value(54.7));
        assert_eq!(vtg.course_magnetic_deg, FieldState::Value(34.4));
        assert_eq!(vtg.speed_kn, FieldState::Value(5.5));
        assert_eq!(vtg.speed_kmh, FieldState::Value(10.2));
    }

    #[test]
    fn decode_vtg_letter_is_judged_before_its_number() {
        let vtg = decode(b"GPVTG,999,X,034.4,M,fast,X,010.2,K,A");
        assert_eq!(vtg.course_true_deg, undefined(b'X'));
        assert_eq!(vtg.speed_kn, undefined(b'X'));
    }

    #[test]
    fn decode_vtg_with_every_field_empty_is_not_available() {
        // A line of gpsd `test/daemon/ublox-lea-5q.log` (BSD-2-Clause),
        // the capture of a u-blox LEA-5Q: what it writes with no fix. The
        // letters are empty with the numbers.
        let raw = parse_raw(b"$GPVTG,,,,,,,,,N*30");
        let vtg = decode_vtg(&raw).expect("parse");
        assert_eq!(vtg.course_true_deg, FieldState::NotAvailable);
        assert_eq!(vtg.course_magnetic_deg, FieldState::NotAvailable);
        assert_eq!(vtg.speed_kn, FieldState::NotAvailable);
        assert_eq!(vtg.speed_kmh, FieldState::NotAvailable);
        assert_eq!(vtg.mode, FieldState::Value(VtgMode::NotValid));
    }

    #[test]
    fn decode_vtg_empty_number_with_its_letter_empty_leaves_the_rest_values() {
        // A line of gpsd `test/daemon/saab-r4.log` (BSD-2-Clause), the
        // capture of a Saab R4 AIS transponder: no magnetic course and no
        // speed in km/h, each with its letter empty too.
        let raw = parse_raw(b"$GPVTG,3.0,T,,,0.50,N,,,D*16");
        let vtg = decode_vtg(&raw).expect("parse");
        assert_eq!(vtg.course_true_deg, FieldState::Value(3.0));
        assert_eq!(vtg.course_magnetic_deg, FieldState::NotAvailable);
        assert_eq!(vtg.speed_kn, FieldState::Value(0.5));
        assert_eq!(vtg.speed_kmh, FieldState::NotAvailable);
        assert_eq!(vtg.mode, FieldState::Value(VtgMode::Differential));
    }

    #[test]
    fn decode_vtg_empty_number_is_not_available_beside_another_letter() {
        let vtg = decode(b"GPVTG,,X,,X,,X,,X,A");
        assert_eq!(vtg.course_true_deg, FieldState::NotAvailable);
        assert_eq!(vtg.course_magnetic_deg, FieldState::NotAvailable);
        assert_eq!(vtg.speed_kn, FieldState::NotAvailable);
        assert_eq!(vtg.speed_kmh, FieldState::NotAvailable);
    }

    // -----------------------------------------------------------------
    // Mode indicator — every recognized variant, through the decoder
    // -----------------------------------------------------------------

    #[test]
    fn decode_vtg_covers_every_recognized_mode() {
        for (letter, expected) in [
            (b"A", VtgMode::Autonomous),
            (b"D", VtgMode::Differential),
            (b"E", VtgMode::Estimated),
            (b"N", VtgMode::NotValid),
            (b"M", VtgMode::Manual),
            (b"S", VtgMode::Simulator),
        ] {
            let mut body = b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,".to_vec();
            body.extend_from_slice(letter);
            assert_eq!(decode(&body).mode, FieldState::Value(expected));
        }
    }

    #[test]
    fn decode_vtg_mode_is_case_insensitive() {
        // Most NMEA sentences use uppercase, but case-insensitivity is
        // a sane default — match what the envelope does for hex digits.
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,d");
        assert_eq!(vtg.mode, FieldState::Value(VtgMode::Differential));
    }

    #[test]
    fn decode_vtg_unnamed_mode_letter_is_invalid_with_the_byte() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,X");
        assert_eq!(
            vtg.mode,
            FieldState::Invalid(Invalid::Undefined(RawCode(i64::from(b'X'))))
        );
    }

    #[test]
    fn decode_vtg_two_byte_mode_is_invalid_without_a_code() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,AD");
        assert_eq!(vtg.mode, FieldState::Invalid(Invalid::Unparsable));
    }

    // -----------------------------------------------------------------
    // Error: too few fields
    // -----------------------------------------------------------------

    #[test]
    fn decode_vtg_without_letters_is_too_few_fields() {
        // Two courses and two speeds with no defined field after any:
        // no text of the standard has this form, and the decoder does
        // not read it.
        let bytes = build(b"GPVTG,054.7,034.4,005.5,010.2");
        let raw = parse_raw(&bytes);
        assert_eq!(
            decode_vtg(&raw).err(),
            Some(Nmea0183DecodeError::NotEnoughFields {
                expected: 8,
                got: 4,
            })
        );
    }

    #[test]
    fn decode_vtg_rejects_too_few_fields() {
        let bytes = build(b"GPVTG,054.7,T,034.4"); // only 3 fields
        let raw = parse_raw(&bytes);
        match decode_vtg(&raw) {
            Err(Nmea0183DecodeError::NotEnoughFields {
                expected: 8,
                got: 3,
            }) => {}
            other => panic!("expected NotEnoughFields, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // An unparsable number is an invalid field, not a sentence failure
    // -----------------------------------------------------------------

    #[test]
    fn decode_vtg_unparsable_speed_is_invalid_and_the_rest_decodes() {
        let vtg = decode(b"GPVTG,054.7,T,034.4,M,not-a-number,N,010.2,K,A");
        assert_eq!(vtg.speed_kn, FieldState::Invalid(Invalid::Unparsable));
        assert!((vtg.speed_kmh.value().unwrap() - 10.2).abs() < 0.01);
        assert_eq!(vtg.mode, FieldState::Value(VtgMode::Autonomous));
    }

    #[test]
    fn decode_vtg_fails_another_sentence_type() {
        // A GGA sentence has the eight fields the decoder needs, so only
        // its sentence type can fail it.
        let bytes = build(b"GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,");
        let raw = parse_raw(&bytes);
        assert_eq!(
            decode_vtg(&raw).err(),
            Some(Nmea0183DecodeError::WrongSentenceType {
                expected: "VTG",
                got: "GGA".into(),
            })
        );
    }
}
