//! HDT — True Heading.

use marlin_field::FieldState;
use marlin_nmea_envelope::RawSentence;

use crate::util::{angle_360, with_defined_field};
use crate::Nmea0183DecodeError;

/// Decoded fields of a `$__HDT` sentence.
///
/// HDT carries the true heading in degrees, then a defined field with
/// the letter `T`, which marks the heading as true. The heading is a
/// value only beside that letter.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct HdtData {
    /// Two-byte talker (e.g. `Some(*b"IN")` for an INS,
    /// `Some(*b"HE")` for a heading sensor).
    pub talker: Option<[u8; 2]>,
    /// True heading in degrees, from 0 to 360 with both ends
    /// included. A number outside that range is invalid, and so is a
    /// number with anything but `T` or `t` in the defined field after
    /// it, with the byte of another letter as its raw code.
    pub heading_true_deg: FieldState<f64>,
}

/// Minimum fields for an HDT payload: the heading and its defined
/// field, the letter `T`.
const HDT_MIN_FIELDS: usize = 2;

/// Decode an HDT sentence.
///
/// # Errors
///
/// - [`Nmea0183DecodeError::WrongSentenceType`] if the sentence type is
///   not `HDT`.
/// - [`Nmea0183DecodeError::NotEnoughFields`] if fewer than 2 fields.
#[allow(clippy::indexing_slicing)] // field count validated above
pub fn decode_hdt(raw: &RawSentence<'_>) -> Result<HdtData, Nmea0183DecodeError> {
    super::check_sentence_type(raw, "HDT")?;
    let f = raw.fields.as_slice();
    if f.len() < HDT_MIN_FIELDS {
        return Err(Nmea0183DecodeError::NotEnoughFields {
            expected: HDT_MIN_FIELDS,
            got: f.len(),
        });
    }

    Ok(HdtData {
        talker: raw.talker,
        heading_true_deg: with_defined_field(f[0], f[1], b'T', angle_360),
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
    use marlin_field::Invalid;

    use super::*;
    use crate::testing::{build, parse_raw, undefined, unparsable};

    #[test]
    fn decode_hdt_basic() {
        let bytes = build(b"INHDT,123.456,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.talker, Some(*b"IN"));
        assert!((hdt.heading_true_deg.value().unwrap() - 123.456).abs() < 0.001);
    }

    #[test]
    fn decode_hdt_holds_the_f64_nearest_the_decimal() {
        // No binary float is 12.3. The field holds the `f64` nearest it,
        // which is what a caller's own `12.3` is; the text read in single
        // precision and widened would be 12.300000190734863.
        let heading: f64 = 12.3;
        let bytes = build(b"HEHDT,12.3,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, FieldState::Value(heading));
    }

    #[test]
    fn decode_hdt_keeps_the_digits_single_precision_would_drop() {
        // Nine digits: single precision holds 123.45678710937500.
        let heading: f64 = 123.456_789;
        let bytes = build(b"HEHDT,123.456789,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, FieldState::Value(heading));
    }

    #[test]
    fn decode_hdt_empty_heading_is_not_available() {
        let bytes = build(b"HEHDT,,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, FieldState::NotAvailable);
    }

    #[test]
    fn decode_hdt_unparsable_heading_is_invalid_not_a_sentence_failure() {
        let bytes = build(b"HEHDT,north,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(
            hdt.heading_true_deg,
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn decode_hdt_non_finite_or_exponent_text_is_invalid() {
        // Rust's float parser accepts these; NMEA numeric text does not.
        for text in [&b"nan"[..], b"inf", b"-inf", b"infinity", b"1e2", b"0x10"] {
            let mut body = b"HEHDT,".to_vec();
            body.extend_from_slice(text);
            body.extend_from_slice(b",T");
            let bytes = build(&body);
            let raw = parse_raw(&bytes);
            let hdt = decode_hdt(&raw).expect("parse");
            assert_eq!(hdt.heading_true_deg, unparsable(), "{text:?}");
        }
    }

    #[test]
    fn decode_hdt_heading_beyond_360_is_invalid() {
        let bytes = build(b"HEHDT,999,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, unparsable());
    }

    #[test]
    fn decode_hdt_negative_heading_is_invalid() {
        let bytes = build(b"HEHDT,-0.5,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, unparsable());
    }

    #[test]
    fn decode_hdt_text_with_a_plus_or_a_bare_fraction_is_a_value() {
        for (text, expected) in [(&b"+12.5"[..], 12.5), (b".5", 0.5)] {
            let mut body = b"HEHDT,".to_vec();
            body.extend_from_slice(text);
            body.extend_from_slice(b",T");
            let bytes = build(&body);
            let raw = parse_raw(&bytes);
            let hdt = decode_hdt(&raw).expect("parse");
            assert_eq!(
                hdt.heading_true_deg,
                FieldState::Value(expected),
                "{text:?}"
            );
        }
    }

    #[test]
    fn decode_hdt_non_utf8_heading_is_invalid() {
        let bytes = build(b"HEHDT,\xFF\xFE,T");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(
            hdt.heading_true_deg,
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    // -----------------------------------------------------------------
    // The defined field: the `T` after the heading
    // -----------------------------------------------------------------

    #[test]
    fn decode_hdt_heading_beside_another_letter_is_invalid_with_the_byte() {
        // A true heading with a wrong letter, or a magnetic heading in
        // the wrong sentence: the decoder does not pick one.
        let bytes = build(b"HEHDT,123.4,M");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, undefined(b'M'));
    }

    #[test]
    fn decode_hdt_heading_beside_a_letter_of_two_bytes_is_invalid_without_a_code() {
        let bytes = build(b"HEHDT,123.4,TT");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, unparsable());
    }

    #[test]
    fn decode_hdt_heading_beside_an_empty_defined_field_is_invalid() {
        let bytes = build(b"HEHDT,123.4,");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, unparsable());
    }

    #[test]
    fn decode_hdt_lowercase_letter_is_accepted() {
        let bytes = build(b"HEHDT,123.4,t");
        let raw = parse_raw(&bytes);
        let hdt = decode_hdt(&raw).expect("parse");
        assert_eq!(hdt.heading_true_deg, FieldState::Value(123.4));
    }

    #[test]
    fn decode_hdt_empty_heading_is_not_available_whatever_is_beside_it() {
        // `,,T` is what a sender with no heading writes. With no number
        // there is nothing another letter could mislabel.
        for body in [&b"HEHDT,,T"[..], b"HEHDT,,", b"HEHDT,,M"] {
            let bytes = build(body);
            let raw = parse_raw(&bytes);
            let hdt = decode_hdt(&raw).expect("parse");
            assert_eq!(hdt.heading_true_deg, FieldState::NotAvailable, "{body:?}");
        }
    }

    #[test]
    fn decode_hdt_letter_is_judged_before_the_heading() {
        for body in [&b"HEHDT,north,M"[..], b"HEHDT,999,M"] {
            let bytes = build(body);
            let raw = parse_raw(&bytes);
            let hdt = decode_hdt(&raw).expect("parse");
            assert_eq!(hdt.heading_true_deg, undefined(b'M'), "{body:?}");
        }
    }

    #[test]
    fn decode_hdt_rejects_too_few_fields() {
        let bytes = build(b"GPHDT,123.4");
        let raw = parse_raw(&bytes);
        match decode_hdt(&raw) {
            Err(Nmea0183DecodeError::NotEnoughFields {
                expected: 2,
                got: 1,
            }) => {}
            other => panic!("expected NotEnoughFields, got {other:?}"),
        }
    }

    #[test]
    fn decode_hdt_fails_another_sentence_type() {
        // A GGA sentence has the two fields the decoder needs, so only
        // its sentence type can fail it.
        let bytes = build(b"GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,");
        let raw = parse_raw(&bytes);
        assert_eq!(
            decode_hdt(&raw).err(),
            Some(Nmea0183DecodeError::WrongSentenceType {
                expected: "HDT",
                got: "GGA".into(),
            })
        );
    }
}
