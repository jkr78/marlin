//! Field-level producers shared by the sentence decoders.
//!
//! Private module: each producer maps one wire field (or one paired
//! field, or a number and its defined field) to a [`FieldState`] and
//! never fails the sentence. Every producer but `reference_target`
//! reads what is empty as [`FieldState::NotAvailable`]: an empty wire
//! field, a paired field with both halves empty, a number that is
//! empty before its defined field. `optional` is no producer: it hands
//! out the bytes of a trailing field for a producer to read.

use alloc::string::{String, ToString};
use core::ops::Neg;
use core::str::FromStr;

use marlin_field::{FieldState, Invalid, RawCode};

/// Decode a numeric field through `T`'s [`FromStr`].
///
/// Empty → `NotAvailable`; text that is not NMEA numeric text, or a
/// parse failure → `Invalid(Unparsable)` (numeric text has no wire
/// integer to carry); else `Value`.
pub(crate) fn number<T: FromStr>(bytes: &[u8]) -> FieldState<T> {
    if bytes.is_empty() {
        return FieldState::NotAvailable;
    }
    numeric_text(bytes)
        .and_then(|s| s.parse::<T>().ok())
        .map_or(FieldState::Invalid(Invalid::Unparsable), FieldState::Value)
}

/// The field as NMEA numeric text: an optional leading sign, then ASCII
/// digits and decimal points only. `None` for anything else, so the
/// spellings Rust's [`FromStr`] would accept but the standard does not
/// (`nan`, `inf`, `1e5`) never become a value.
///
/// A decimal point with digits before it and none after it stays
/// numeric text, and a field that may carry a fraction reads it as no
/// fraction (`545.` is 545): the sample sentences of the standard write
/// a number that way (`275.`). An integer field carries no fraction:
/// with a decimal point in it, it is invalid.
fn numeric_text(bytes: &[u8]) -> Option<&str> {
    let digits = match bytes {
        [b'+' | b'-', rest @ ..] => rest,
        _ => bytes,
    };
    if digits.iter().all(|b| b.is_ascii_digit() || *b == b'.') {
        core::str::from_utf8(bytes).ok()
    } else {
        None
    }
}

/// Decode a one-byte letter code through `from_byte`, which names the
/// bytes the enum defines (case-insensitively).
///
/// Empty → `NotAvailable`; one named byte → `Value`; one unnamed byte →
/// `Invalid(Undefined(RawCode(byte)))`; two or more bytes →
/// `Invalid(Unparsable)`.
pub(crate) fn code<E>(bytes: &[u8], from_byte: fn(u8) -> Option<E>) -> FieldState<E> {
    match bytes {
        [] => FieldState::NotAvailable,
        &[byte] => from_byte(byte).map_or(
            FieldState::Invalid(Invalid::Undefined(RawCode(byte.into()))),
            FieldState::Value,
        ),
        _ => FieldState::Invalid(Invalid::Unparsable),
    }
}

/// Decode a text field into an owned `String`.
///
/// Empty → `NotAvailable`; non-UTF-8 → `Invalid(Unparsable)`; else
/// `Value`. Real NMEA text is ASCII.
pub(crate) fn text(bytes: &[u8]) -> FieldState<String> {
    if bytes.is_empty() {
        return FieldState::NotAvailable;
    }
    core::str::from_utf8(bytes).map_or(FieldState::Invalid(Invalid::Unparsable), |s| {
        FieldState::Value(s.to_string())
    })
}

/// Decode a paired field: a magnitude field and its sign-letter field
/// into one signed value.
///
/// `positive` and `negative` are the two letters the pair defines
/// (`N`/`S`, `E`/`W`), matched case-insensitively; `magnitude_of` turns
/// the magnitude text into the unsigned value, `None` when it cannot.
///
/// The magnitude has no sign of its own: the letter alone gives the
/// direction. With a leading `-` the text has two readings (`-3.1,W` is
/// 3.1 west with a sign that says it twice, or 3.1 east with both
/// applied), so it is not read. A leading `+` has one reading and is
/// not read either: the standard never writes it, and "no sign" is one
/// rule.
///
/// Both empty → `NotAvailable`; exactly one empty → `Invalid(Unparsable)`;
/// one-byte letter outside the pair → `Invalid(Undefined(RawCode(byte)))`;
/// letter of two or more bytes → `Invalid(Unparsable)`; a magnitude with
/// a sign, or one the decoder cannot read → `Invalid(Unparsable)`; else
/// `Value(signed)`. The letter is judged before the magnitude.
pub(crate) fn paired<T: Neg<Output = T>>(
    magnitude_bytes: &[u8],
    sign_bytes: &[u8],
    positive: u8,
    negative: u8,
    magnitude_of: fn(&str) -> Option<T>,
) -> FieldState<T> {
    let negate = match (magnitude_bytes.is_empty(), sign_bytes) {
        (true, []) => return FieldState::NotAvailable,
        (false, &[letter]) if letter.eq_ignore_ascii_case(&positive) => false,
        (false, &[letter]) if letter.eq_ignore_ascii_case(&negative) => true,
        (false, &[letter]) => {
            return FieldState::Invalid(Invalid::Undefined(RawCode(letter.into())))
        }
        // A half-filled pair, or a letter of two or more bytes.
        _ => return FieldState::Invalid(Invalid::Unparsable),
    };
    let magnitude = match magnitude_bytes {
        [b'+' | b'-', ..] => None,
        _ => numeric_text(magnitude_bytes).and_then(magnitude_of),
    };
    match magnitude {
        Some(m) if negate => FieldState::Value(-m),
        Some(m) => FieldState::Value(m),
        None => FieldState::Invalid(Invalid::Unparsable),
    }
}

/// Decode a latitude paired field (`ddmm[.mm]` with `N`/`S`) into signed
/// decimal degrees, north positive. A magnitude that is not in the form
/// [`degrees_from_dm`] reads, or is beyond 90°, is `Invalid(Unparsable)`.
pub(crate) fn latitude(value_bytes: &[u8], hemi_bytes: &[u8]) -> FieldState<f64> {
    paired(value_bytes, hemi_bytes, b'N', b'S', |s| {
        degrees_from_dm(s, 2).filter(|d| (0.0..=90.0).contains(d))
    })
}

/// Decode a longitude paired field (`dddmm[.mm]` with `E`/`W`) into
/// signed decimal degrees, east positive. A magnitude that is not in the
/// form [`degrees_from_dm`] reads, or is beyond 180°, is
/// `Invalid(Unparsable)`.
pub(crate) fn longitude(value_bytes: &[u8], hemi_bytes: &[u8]) -> FieldState<f64> {
    paired(value_bytes, hemi_bytes, b'E', b'W', |s| {
        degrees_from_dm(s, 3).filter(|d| (0.0..=180.0).contains(d))
    })
}

/// Decode a degrees magnitude paired with an `E`/`W` direction into a
/// signed `f64` (`E` positive, `W` negative): HDG deviation and
/// variation, RMC magnetic variation. The magnitude is numeric text
/// with no sign, read as [`number`] reads it; with a sign, or when it
/// does not parse, it is `Invalid(Unparsable)`.
///
/// A magnitude above 180 is `Invalid(Unparsable)` as well. The standard
/// gives the fields no range; the bound is the one of the quantity, an
/// angle east or west of a reference, as 90 is the one of a latitude.
/// A sender that has no variation may write `999.9`.
pub(crate) fn signed_ew(magnitude_bytes: &[u8], dir_bytes: &[u8]) -> FieldState<f64> {
    paired(magnitude_bytes, dir_bytes, b'E', b'W', |s| {
        s.parse::<f64>()
            .ok()
            .filter(|degrees| (0.0..=180.0).contains(degrees))
    })
}

/// Decode a heading, a course or a bearing: degrees clockwise from a
/// reference (true north, magnetic north or the bow), from 0 to 360
/// with both ends included.
///
/// The text is read as [`number`] reads it. A number below 0 or above
/// 360 is `Invalid(Unparsable)`. The standard gives these fields no
/// range; the bound is the one of the quantity, and a sender that
/// writes `999` may mean that it has no data. 360 is a value and stays
/// 360: a sender that rounds 359.96 to one decimal writes `360.0`. The
/// rule reads the number and not the text, so `-0.0` is a value too.
pub(crate) fn angle_360(bytes: &[u8]) -> FieldState<f64> {
    match number(bytes) {
        FieldState::Value(degrees) if !(0.0..=360.0).contains(&degrees) => {
            FieldState::Invalid(Invalid::Unparsable)
        }
        state => state,
    }
}

/// Decode a number with the defined field that qualifies it: the
/// field after it, whose content the sentence definition fixes to one
/// letter (`constant`), such as the `T` after the heading of HDT or the
/// `M` after the altitude of GGA. `read` is the producer of the number.
///
/// The number is a value only beside its letter, matched
/// case-insensitively. With another letter the text has two readings
/// (`123.4,M` in an HDT is a true heading with a wrong letter, or a
/// magnetic heading in the wrong sentence), so it is not read. No
/// sender is known to write another letter, or a number with none.
///
/// The two fields are not a paired field: the letter gives the number
/// no sign, and a sender with no number writes the letter all the same
/// (`,,T`) or leaves both empty.
///
/// Empty number → `NotAvailable`, whatever the defined field holds;
/// else the letter → what `read` gives the number; another one byte →
/// `Invalid(Undefined(RawCode(byte)))`; empty, or two or more bytes →
/// `Invalid(Unparsable)`. The letter is judged before the number.
pub(crate) fn with_defined_field<T>(
    number_bytes: &[u8],
    defined_bytes: &[u8],
    constant: u8,
    read: fn(&[u8]) -> FieldState<T>,
) -> FieldState<T> {
    match (number_bytes, defined_bytes) {
        ([], _) => FieldState::NotAvailable,
        (_, &[letter]) if letter.eq_ignore_ascii_case(&constant) => read(number_bytes),
        (_, &[letter]) => FieldState::Invalid(Invalid::Undefined(RawCode(letter.into()))),
        _ => FieldState::Invalid(Invalid::Unparsable),
    }
}

/// The bytes of an optional trailing field: empty when the sentence is
/// too short to carry it, which decodes like an empty field.
pub(crate) fn optional<'a>(fields: &[&'a [u8]], index: usize) -> &'a [u8] {
    fields.get(index).copied().unwrap_or_default()
}

/// Decode the radar reference-target flag.
///
/// Empty → `Value(false)`, the standard's encoding of "not the reference
/// target", never `NotAvailable`; `R`/`r` → `Value(true)`; other one
/// byte → `Invalid(Undefined(RawCode(byte)))`; two or more bytes →
/// `Invalid(Unparsable)`.
pub(crate) fn reference_target(bytes: &[u8]) -> FieldState<bool> {
    match bytes {
        [] => FieldState::Value(false),
        &[byte] if byte.eq_ignore_ascii_case(&b'R') => FieldState::Value(true),
        &[byte] => FieldState::Invalid(Invalid::Undefined(RawCode(byte.into()))),
        _ => FieldState::Invalid(Invalid::Unparsable),
    }
}

/// Coordinate text to unsigned decimal degrees: `degree_digits` digits
/// of degrees, two digits of minutes, then an optional decimal point
/// and fraction of minutes (`ddmm[.mm]` for a latitude, `dddmm[.mm]` for
/// a longitude).
///
/// The standard fixes both digit counts, with leading zeros, and gives
/// the field no sign: the hemisphere letter carries the direction. Text
/// with fewer or more digits before the point is not read, since only
/// the fixed width tells degrees and minutes from decimal degrees
/// (`48.1173` would be 48 minutes). Minutes are below 60. The fraction
/// has any number of digits, and a decimal point with none after it
/// reads as no fraction.
///
/// The result is the degrees plus the minutes over 60, each read from
/// its own digits.
fn degrees_from_dm(text: &str, degree_digits: usize) -> Option<f64> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.len() != degree_digits + 2 || !all_digits(whole) || !all_digits(fraction) {
        return None;
    }
    // Every byte before the point is an ASCII digit, so the split falls
    // on a character boundary.
    let (degrees, minutes) = text.split_at_checked(degree_digits)?;
    if !minutes.starts_with(|tens| ('0'..='5').contains(&tens)) {
        return None;
    }
    let degrees: f64 = degrees.parse().ok()?;
    let minutes: f64 = minutes.parse().ok()?;
    Some(degrees + minutes / 60.0)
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

    #[test]
    fn number_reads_a_decimal_point_with_no_digits_after_it_as_no_fraction() {
        assert_eq!(number::<f64>(b"545."), FieldState::Value(545.0));
    }

    #[test]
    fn number_integer_field_with_a_decimal_point_is_invalid() {
        assert_eq!(
            number::<u8>(b"08."),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn latitude_reads_a_decimal_point_with_no_digits_after_it_as_no_fraction() {
        // 48 degrees and 7 minutes north.
        assert_eq!(
            latitude(b"4807.", b"N"),
            FieldState::Value(48.0 + 7.0 / 60.0)
        );
    }

    #[test]
    fn latitude_with_three_or_five_digits_before_the_point_is_invalid() {
        // Two digits of degrees and two of minutes: 8 degrees is `08`.
        // Read as `81` and `2.038`, or as `01` and `207.038` cut to
        // fit, either text would pass every other rule.
        assert_eq!(
            latitude(b"812.038", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            latitude(b"01207.038", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn longitude_with_four_or_six_digits_before_the_point_is_invalid() {
        // Three digits of degrees and two of minutes: 11 degrees is `011`.
        assert_eq!(
            longitude(b"1131.000", b"E"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            longitude(b"001131.000", b"E"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn coordinate_with_one_digit_before_the_point_is_invalid() {
        // The text of 7.5 decimal degrees, which is not 7.5 minutes.
        assert_eq!(
            latitude(b"7.5", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            longitude(b"7.5", b"E"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn latitude_with_a_sign_is_invalid() {
        // The hemisphere letter carries the direction. A sign in the
        // place of a digit keeps the count of four before the point.
        assert_eq!(
            latitude(b"+807.038", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            latitude(b"-007.038", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            latitude(b"+4807.038", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn signed_ew_magnitude_with_a_minus_is_invalid() {
        // The letter carries the direction. With a minus as well the
        // text has two readings: 3.1 degrees west with a sign that says
        // it twice, or 3.1 degrees east with both applied.
        assert_eq!(
            signed_ew(b"-3.1", b"W"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            signed_ew(b"-3.1", b"E"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn signed_ew_magnitude_with_a_plus_is_invalid() {
        assert_eq!(
            signed_ew(b"+3.1", b"W"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            signed_ew(b"+3.1", b"E"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn signed_ew_magnitude_of_zero_with_a_sign_is_invalid() {
        // The rule reads the text: a sign on a zero is a sign.
        assert_eq!(
            signed_ew(b"-0.0", b"E"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn signed_ew_magnitude_with_no_sign_takes_its_direction_from_the_letter() {
        assert_eq!(signed_ew(b"3.1", b"E"), FieldState::Value(3.1));
        assert_eq!(signed_ew(b"3.1", b"W"), FieldState::Value(-3.1));
    }

    #[test]
    fn signed_ew_letter_outside_the_pair_is_judged_before_the_sign() {
        assert_eq!(
            signed_ew(b"-3.1", b"X"),
            FieldState::Invalid(Invalid::Undefined(RawCode(i64::from(b'X'))))
        );
    }

    #[test]
    fn signed_ew_magnitude_of_180_is_a_value_either_way() {
        assert_eq!(signed_ew(b"180.0", b"E"), FieldState::Value(180.0));
        assert_eq!(signed_ew(b"180.0", b"W"), FieldState::Value(-180.0));
    }

    #[test]
    fn signed_ew_magnitude_above_180_is_invalid() {
        // A deviation or a variation is an angle east or west of a
        // reference, so it ends at 180. One sender has 999.9 in every
        // sentence, which reads as its mark for no variation. 400
        // digits read as infinity.
        for (magnitude, letter) in [
            (&b"180.1"[..], b"E"),
            (b"180.1", b"W"),
            (b"360.0", b"E"),
            (b"999.9", b"E"),
            (&[b'9'; 400], b"E"),
        ] {
            assert_eq!(
                signed_ew(magnitude, letter),
                FieldState::Invalid(Invalid::Unparsable),
                "{magnitude:?}"
            );
        }
    }

    #[test]
    fn angle_360_reads_a_number_from_0_to_360() {
        assert_eq!(angle_360(b"0"), FieldState::Value(0.0));
        assert_eq!(angle_360(b"359.9"), FieldState::Value(359.9));
        assert_eq!(angle_360(b"+12.5"), FieldState::Value(12.5));
        assert_eq!(angle_360(b""), FieldState::NotAvailable);
    }

    #[test]
    fn angle_360_of_exactly_360_is_a_value_as_sent() {
        // A sender that rounds 359.96 to one decimal writes 360.0. The
        // field holds 360, not 0.
        for text in [&b"360"[..], b"360.0", b"360.00"] {
            assert_eq!(angle_360(text), FieldState::Value(360.0), "{text:?}");
        }
    }

    #[test]
    fn angle_360_above_360_is_invalid() {
        for text in [&b"360.1"[..], b"360.5", b"720.0", b"999"] {
            assert_eq!(
                angle_360(text),
                FieldState::Invalid(Invalid::Unparsable),
                "{text:?}"
            );
        }
    }

    #[test]
    fn angle_360_below_zero_is_invalid() {
        for text in [&b"-5"[..], b"-0.5"] {
            assert_eq!(
                angle_360(text),
                FieldState::Invalid(Invalid::Unparsable),
                "{text:?}"
            );
        }
    }

    #[test]
    fn angle_360_of_negative_zero_is_a_value_as_sent() {
        // The rule reads the number, and -0.0 is not below 0. A sender
        // that rounds -0.04 to one decimal writes it.
        let angle = angle_360(b"-0.0");
        assert_eq!(angle, FieldState::Value(0.0));
        assert!(
            angle.value().is_some_and(f64::is_sign_negative),
            "the sign of the zero is kept"
        );
    }

    #[test]
    fn angle_360_of_more_digits_than_an_f64_holds_is_invalid() {
        // 400 digits read as infinity, which is beyond 360.
        assert_eq!(
            angle_360(&[b'9'; 400]),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn latitude_minutes_of_60_or_more_are_invalid() {
        assert_eq!(
            latitude(b"4860.000", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            latitude(b"4875.000", b"N"),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn latitude_minutes_just_below_60_are_a_value() {
        assert_eq!(
            latitude(b"4859.999", b"N"),
            FieldState::Value(48.0 + 59.999 / 60.0)
        );
    }

    #[test]
    fn latitude_with_no_decimal_point_is_a_value() {
        // 48 degrees and 7 minutes north.
        assert_eq!(
            latitude(b"4807", b"N"),
            FieldState::Value(48.0 + 7.0 / 60.0)
        );
    }

    #[test]
    fn latitude_reads_a_fraction_of_seven_digits_in_full() {
        // 44 degrees and 4.1237962 minutes north, as a survey-grade GNSS
        // unit writes it.
        assert_eq!(
            latitude(b"4404.1237962", b"N"),
            FieldState::Value(44.0 + 4.123_796_2 / 60.0)
        );
    }

    #[test]
    fn latitude_minutes_below_60_in_the_text_are_a_value_when_they_round_to_60() {
        // The rule reads the digits. These minutes are below 60 as
        // written, and the nearest `f64` to them is 60.
        assert_eq!(
            latitude(b"4859.99999999999999999999", b"N"),
            FieldState::Value(49.0)
        );
    }

    #[test]
    fn degrees_from_dm_takes_only_digits_before_the_point() {
        // `paired` stops a signed magnitude before a coordinate producer
        // reads it; the reader does not lean on that.
        assert_eq!(degrees_from_dm("+807.038", 2), None);
    }

    #[test]
    fn degrees_from_dm_takes_only_digits_in_the_fraction() {
        // `numeric_text` stops this text before a coordinate producer
        // reads it; the reader does not lean on that.
        assert_eq!(degrees_from_dm("4807.1e5", 2), None);
    }

    #[test]
    fn with_defined_field_beside_its_letter_gives_the_number_its_own_state() {
        assert_eq!(
            with_defined_field(b"123.4", b"T", b'T', angle_360),
            FieldState::Value(123.4)
        );
        assert_eq!(
            with_defined_field(b"545.4", b"M", b'M', number::<f64>),
            FieldState::Value(545.4)
        );
        // The rules of the number stand: its range and its text.
        assert_eq!(
            with_defined_field(b"999", b"T", b'T', angle_360),
            FieldState::Invalid(Invalid::Unparsable)
        );
        assert_eq!(
            with_defined_field(b"north", b"T", b'T', angle_360),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn with_defined_field_takes_its_letter_in_either_case() {
        assert_eq!(
            with_defined_field(b"123.4", b"t", b'T', angle_360),
            FieldState::Value(123.4)
        );
    }

    #[test]
    fn with_defined_field_another_letter_is_invalid_with_the_byte() {
        // An HDT that says `M` has two readings: a true heading with a
        // wrong letter, or a magnetic heading in the wrong sentence.
        assert_eq!(
            with_defined_field(b"123.4", b"M", b'T', angle_360),
            FieldState::Invalid(Invalid::Undefined(RawCode(i64::from(b'M'))))
        );
        // An altitude in feet is not an altitude in meters.
        assert_eq!(
            with_defined_field(b"545.4", b"F", b'M', number::<f64>),
            FieldState::Invalid(Invalid::Undefined(RawCode(i64::from(b'F'))))
        );
    }

    #[test]
    fn with_defined_field_another_byte_that_is_no_letter_is_invalid_with_the_byte() {
        // The rule reads one byte, whatever it is: a digit, a space, a
        // byte that is not ASCII.
        for byte in [b'1', b' ', 0xC3] {
            assert_eq!(
                with_defined_field(b"123.4", &[byte], b'T', angle_360),
                FieldState::Invalid(Invalid::Undefined(RawCode(i64::from(byte)))),
                "{byte:#04x}"
            );
        }
    }

    #[test]
    fn with_defined_field_letter_of_two_bytes_is_invalid_without_a_code() {
        assert_eq!(
            with_defined_field(b"123.4", b"TT", b'T', angle_360),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn with_defined_field_number_beside_an_empty_letter_is_invalid() {
        // A number is a value only beside its letter. No sender is known
        // to write one without.
        assert_eq!(
            with_defined_field(b"123.4", b"", b'T', angle_360),
            FieldState::Invalid(Invalid::Unparsable)
        );
    }

    #[test]
    fn with_defined_field_empty_number_is_not_available_whatever_is_beside_it() {
        // `,,T` and `,,` are both ordinary traffic. Another letter has
        // no number to mislabel.
        for defined in [&b"T"[..], b"", b"M", b"TT"] {
            assert_eq!(
                with_defined_field(b"", defined, b'T', angle_360),
                FieldState::NotAvailable,
                "{defined:?}"
            );
        }
    }

    #[test]
    fn with_defined_field_letter_is_judged_before_the_number() {
        for number_text in [&b"north"[..], b"999"] {
            assert_eq!(
                with_defined_field(number_text, b"M", b'T', angle_360),
                FieldState::Invalid(Invalid::Undefined(RawCode(i64::from(b'M')))),
                "{number_text:?}"
            );
        }
    }
}
