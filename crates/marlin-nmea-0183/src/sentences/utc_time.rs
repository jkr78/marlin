//! UTC time-of-day (`hhmmss[.ss]`) and calendar date (`ddmmyy`).

use core::str::FromStr;

/// UTC time-of-day with millisecond resolution.
///
/// NMEA encodes UTC as `hhmmss[.ss]` — two-digit hour, two-digit
/// minute, two-digit second, optional fractional second of any number
/// of digits. This struct preserves resolution down to milliseconds;
/// sub-millisecond fractions are truncated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::exhaustive_structs)] // a time of day: closed by definition
pub struct UtcTime {
    /// Hour (0..=23).
    pub hour: u8,
    /// Minute (0..=59).
    pub minute: u8,
    /// Second (0..=60 — NMEA allows 60 for leap seconds).
    pub second: u8,
    /// Millisecond (0..=999).
    pub millisecond: u16,
}

/// Error from parsing a [`UtcTime`]: the text is not `hhmmss[.sss]`
/// with the hour, minute and second in range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
#[error("not a UTC time of the form hhmmss[.sss]")]
pub struct ParseUtcTimeError;

impl FromStr for UtcTime {
    type Err = ParseUtcTimeError;

    /// Parse `hhmmss[.ss]`, with any number of fraction digits: those
    /// beyond three are truncated; fewer are padded (`.1` is 100 ms).
    /// A decimal point with no digits after it reads as no fraction
    /// (`123519.` is 12:35:19.000): the sample sentences of the standard
    /// write a number that way (`275.`).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (fixed, frac) = s.split_once('.').unwrap_or((s, ""));
        let &[h1, h2, m1, m2, s1, s2] = fixed.as_bytes() else {
            return Err(ParseUtcTimeError);
        };
        let pair = |tens, ones| two_digits(tens, ones).ok_or(ParseUtcTimeError);
        let hour = pair(h1, h2)?;
        let minute = pair(m1, m2)?;
        let second = pair(s1, s2)?;
        if hour > 23 || minute > 59 || second > 60 {
            return Err(ParseUtcTimeError);
        }

        let millisecond = if frac.is_empty() {
            0
        } else if !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ParseUtcTimeError);
        } else {
            let three: alloc::string::String = frac
                .chars()
                .chain(core::iter::repeat('0'))
                .take(3)
                .collect();
            three.parse::<u16>().map_err(|_| ParseUtcTimeError)?
        };

        Ok(Self {
            hour,
            minute,
            second,
            millisecond,
        })
    }
}

/// UTC calendar date as carried by RMC's `ddmmyy` field.
///
/// The 2-digit year is preserved verbatim — the spec does not pin a
/// pivot year for century resolution, and different vendors use
/// different rules. Consumers convert to a full year by their own
/// policy (typically `+ 2000` if `year_yy < 80`, else `+ 1900`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::exhaustive_structs)] // a calendar date: closed by definition
pub struct UtcDate {
    /// Day of month (1..=31).
    pub day: u8,
    /// Month of year (1..=12).
    pub month: u8,
    /// Year, last two digits (0..=99).
    pub year_yy: u8,
}

/// Error from parsing a [`UtcDate`]: the text is not six digits
/// `ddmmyy` with the day in 1..=31 and the month in 1..=12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
#[error("not a UTC date of the form ddmmyy")]
pub struct ParseUtcDateError;

impl FromStr for UtcDate {
    type Err = ParseUtcDateError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let &[d1, d2, m1, m2, y1, y2] = s.as_bytes() else {
            return Err(ParseUtcDateError);
        };
        let pair = |tens, ones| two_digits(tens, ones).ok_or(ParseUtcDateError);
        let day = pair(d1, d2)?;
        let month = pair(m1, m2)?;
        let year_yy = pair(y1, y2)?;
        if !(1..=31).contains(&day) || !(1..=12).contains(&month) {
            return Err(ParseUtcDateError);
        }
        Ok(Self {
            day,
            month,
            year_yy,
        })
    }
}

/// The number that two ASCII digits spell, tens first. `None` when either
/// byte is not a digit, so a sign or a byte of a multi-byte character is
/// never read as one.
fn two_digits(tens: u8, ones: u8) -> Option<u8> {
    if tens.is_ascii_digit() && ones.is_ascii_digit() {
        Some((tens - b'0') * 10 + (ones - b'0'))
    } else {
        None
    }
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

    #[test]
    fn parses_hhmmss_no_fraction() {
        let t: UtcTime = "123519".parse().unwrap();
        assert_eq!(
            t,
            UtcTime {
                hour: 12,
                minute: 35,
                second: 19,
                millisecond: 0
            }
        );
    }

    #[test]
    fn parses_hhmmss_with_fraction() {
        let t: UtcTime = "092750.123".parse().unwrap();
        assert_eq!(
            t,
            UtcTime {
                hour: 9,
                minute: 27,
                second: 50,
                millisecond: 123
            }
        );
    }

    #[test]
    fn parses_hhmmss_with_short_fraction_pads() {
        // `.1` means 100 ms, not 1 ms.
        let t: UtcTime = "000000.1".parse().unwrap();
        assert_eq!(t.millisecond, 100);
    }

    #[test]
    fn reads_a_decimal_point_with_no_digits_after_it_as_no_fraction() {
        let t: UtcTime = "123519.".parse().unwrap();
        assert_eq!(
            t,
            UtcTime {
                hour: 12,
                minute: 35,
                second: 19,
                millisecond: 0
            }
        );
    }

    #[test]
    fn rejects_bad_length() {
        assert_eq!("12345".parse::<UtcTime>(), Err(ParseUtcTimeError));
        assert_eq!("1234567".parse::<UtcTime>(), Err(ParseUtcTimeError));
    }

    #[test]
    fn rejects_out_of_range_hour() {
        assert_eq!("243000".parse::<UtcTime>(), Err(ParseUtcTimeError));
    }

    #[test]
    fn rejects_non_digit_fraction() {
        assert_eq!("123519.ab".parse::<UtcTime>(), Err(ParseUtcTimeError));
    }

    #[test]
    fn rejects_a_sign_in_place_of_a_digit() {
        // A sign is no digit: `u8::from_str` would read "+1" as 1.
        for text in ["+12345", "12+345", "1234+5"] {
            assert_eq!(text.parse::<UtcTime>(), Err(ParseUtcTimeError), "{text}");
        }
    }

    #[test]
    fn rejects_every_ascii_byte_that_is_no_digit_in_each_place() {
        for place in 0..6 {
            for byte in (0..=0x7F_u8).filter(|byte| !byte.is_ascii_digit()) {
                let mut bytes = *b"000000";
                bytes[place] = byte;
                let text = core::str::from_utf8(&bytes).unwrap();
                assert_eq!(text.parse::<UtcTime>(), Err(ParseUtcTimeError), "{text:?}");
            }
        }
    }

    #[test]
    fn rejects_multi_byte_text_without_a_panic() {
        // Six bytes: `é` is two, and lies across the minute and the second.
        assert_eq!("123é5".parse::<UtcTime>(), Err(ParseUtcTimeError));
    }

    #[test]
    fn allows_leap_second() {
        // 23:59:60 is valid for a positive leap second.
        let t: UtcTime = "235960".parse().unwrap();
        assert_eq!(t.second, 60);
    }

    #[test]
    fn utc_date_parses_ddmmyy() {
        let d: UtcDate = "230394".parse().unwrap();
        assert_eq!(
            d,
            UtcDate {
                day: 23,
                month: 3,
                year_yy: 94
            }
        );
    }

    #[test]
    fn utc_date_rejects_wrong_length() {
        assert_eq!("23039".parse::<UtcDate>(), Err(ParseUtcDateError));
    }

    #[test]
    fn utc_date_rejects_invalid_month() {
        assert_eq!("231394".parse::<UtcDate>(), Err(ParseUtcDateError));
    }

    #[test]
    fn utc_date_rejects_zero_day() {
        assert_eq!("000394".parse::<UtcDate>(), Err(ParseUtcDateError));
    }

    #[test]
    fn utc_date_rejects_a_sign_in_place_of_a_digit() {
        // A sign is no digit: `u8::from_str` would read "+1" as 1.
        for text in ["+10394", "23+394", "2303+4"] {
            assert_eq!(text.parse::<UtcDate>(), Err(ParseUtcDateError), "{text}");
        }
    }

    #[test]
    fn utc_date_rejects_every_ascii_byte_that_is_no_digit_in_each_place() {
        for place in 0..6 {
            for byte in (0..=0x7F_u8).filter(|byte| !byte.is_ascii_digit()) {
                let mut bytes = *b"010100";
                bytes[place] = byte;
                let text = core::str::from_utf8(&bytes).unwrap();
                assert_eq!(text.parse::<UtcDate>(), Err(ParseUtcDateError), "{text:?}");
            }
        }
    }

    #[test]
    fn utc_date_rejects_multi_byte_text_without_a_panic() {
        // Six bytes: `é` is two, and lies across the month and the year.
        assert_eq!("123é5".parse::<UtcDate>(), Err(ParseUtcDateError));
    }

    #[test]
    fn parse_errors_display_the_expected_form() {
        assert_eq!(
            ParseUtcTimeError.to_string(),
            "not a UTC time of the form hhmmss[.sss]"
        );
        assert_eq!(
            ParseUtcDateError.to_string(),
            "not a UTC date of the form ddmmyy"
        );
    }
}
