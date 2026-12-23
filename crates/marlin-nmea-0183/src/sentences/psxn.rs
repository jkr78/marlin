//! PSXN — Kongsberg-family proprietary motion sentence.
//!
//! # Wire format
//!
//! ```text
//! $PSXN,<id>,<token>,<data0>,<data1>,<data2>,<data3>,<data4>,<data5>*hh
//! ```
//!
//! The six `dataN` wire fields, the data fields below, carry scalar
//! numeric values whose **meaning is determined by install-time sensor
//! configuration**, not by the sentence itself. Each data field may
//! carry roll, pitch, heave, a sine-encoded variant of roll/pitch, or
//! nothing — selected per-install by the motion-sensor operator.
//!
//! Callers configure this via a [`PsxnLayout`] and pass it to
//! [`decode_psxn`]. The output is always the same [`PsxnData`] struct,
//! so caller code doesn't branch on layout.
//!
//! # `id` and `token`
//!
//! - `id` is an integer the sensor emits for application-layer
//!   interpretation (e.g. some systems use specific values to signal
//!   quality presets). This crate stores it as-is; downstream logic
//!   decides what to do with it.
//! - `token` is an opaque pass-through field. Owned bytes are returned
//!   so callers can hold them after the [`RawSentence`] is dropped.
//!
//! # Sine-encoded data fields (legacy "Hippy")
//!
//! Some motion sensors don't emit Euler angles; they emit components
//! of the gravity vector projected onto vessel axes. The
//! [`PsxnSlot::RollSineEncoded`] and [`PsxnSlot::PitchSineEncoded`]
//! variants cover these encodings. The decoder recovers angles via
//! inverse trig; see each variant's docs for the exact formula.
//!
//! # Legacy config string compatibility
//!
//! Legacy Python pipelines use a short string like `"rphx"` or
//! `"sqhx1"` to describe the layout. [`PsxnLayout`] implements
//! [`core::str::FromStr`] so those strings parse directly — useful for
//! config files carrying pre-existing operator-set layouts.

use alloc::vec::Vec;
use core::str::FromStr;

use marlin_field::{FieldState, Invalid};
use marlin_nmea_envelope::RawSentence;

use crate::util::number;
use crate::Nmea0183DecodeError;

// ---------------------------------------------------------------------------
// Output struct
// ---------------------------------------------------------------------------

/// Decoded fields of a `$PSXN` sentence.
///
/// Always the same shape regardless of which [`PsxnLayout`] was used to
/// decode. A quantity no data field carries under the layout, or whose
/// data field is empty on the wire, is not available. The roll and pitch
/// angles are derived, but carry a field state like every other field so
/// the crate has one convention: a data field the decoder cannot read, or
/// a sine-encoded value no angle can produce, is invalid.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PsxnData {
    /// `id` field from the wire (application-specific meaning).
    pub id: FieldState<u16>,
    /// `token` field from the wire — opaque pass-through. Preserved as
    /// owned bytes so callers can keep it after the [`RawSentence`] is
    /// dropped. Never invalid: any bytes are the token.
    pub token: FieldState<Vec<u8>>,
    /// Roll in degrees, under every layout.
    pub roll_deg: FieldState<f64>,
    /// Pitch in degrees, under every layout.
    pub pitch_deg: FieldState<f64>,
    /// Heave displacement in meters (positive = up by convention;
    /// verify against your sensor ICD).
    pub heave_m: FieldState<f64>,
}

// ---------------------------------------------------------------------------
// PsxnSlot / PsxnLayout
// ---------------------------------------------------------------------------

/// Meaning of one of the six `dataN` data fields in a PSXN sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PsxnSlot {
    /// The data field carries roll directly: in radians, or in degrees
    /// when [`PsxnLayout::angles_in_degrees`] is `true`.
    Roll,
    /// The data field carries pitch directly. Same unit convention as
    /// [`Self::Roll`].
    Pitch,
    /// The data field carries heave displacement in meters.
    Heave,
    /// The data field carries the sine-encoded roll component
    /// `sin(roll) * cos(pitch)`.
    ///
    /// The decoder recovers roll via `asin(value / cos(pitch))`. This
    /// requires the layout to **also** contain a source of pitch
    /// ([`Self::Pitch`] or [`Self::PitchSineEncoded`]); if no pitch is
    /// available, `roll_deg` takes the pitch's state; if `cos(pitch)` is
    /// too close to zero (gimbal lock) or the ratio is outside ±1,
    /// `roll_deg` is invalid.
    ///
    /// Legacy Python called this `rollHippy`. The encoding is common
    /// on TSS-family hydrographic sensors.
    RollSineEncoded,
    /// The data field carries the negated sine of pitch: `-sin(pitch)`.
    ///
    /// The decoder recovers pitch via `asin(-value)`. Legacy Python
    /// called this `pitchHippy`.
    PitchSineEncoded,
    /// The data field is present on the wire but has no defined meaning
    /// — read and discarded.
    Ignored,
}

/// Configuration for how PSXN `dataN` data fields map to motion
/// quantities.
///
/// One layout applies for the lifetime of a sensor install; all PSXN
/// sentences from that sensor are decoded with the same layout. In a
/// multi-sensor setup, callers can use [`decode_psxn`] directly with a
/// per-sensor layout instead of the top-level dispatcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct PsxnLayout {
    /// Meaning of each data field: `slots[0]` is that of `data0`
    /// (overall sentence field index 2).
    pub slots: [PsxnSlot; 6],
    /// The unit of the data fields a [`PsxnSlot::Roll`] or a
    /// [`PsxnSlot::Pitch`] names. `false` (default) — the sensor sends
    /// them in radians and the decoder converts them to degrees. `true`
    /// — the sensor already sends degrees and the decoder takes them as
    /// they are. Set by the character `1` of a layout string.
    ///
    /// A sine-encoded data field is not an angle and is not affected:
    /// the angle recovered from it is in degrees either way.
    pub angles_in_degrees: bool,
}

impl Default for PsxnLayout {
    /// `rphx` with degree conversion: roll / pitch / heave / ignored ×
    /// 3. Matches the legacy default.
    fn default() -> Self {
        Self {
            slots: [
                PsxnSlot::Roll,
                PsxnSlot::Pitch,
                PsxnSlot::Heave,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
            ],
            angles_in_degrees: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Legacy layout-string parser
// ---------------------------------------------------------------------------

/// Error from parsing a legacy PSXN layout string like `"rphx1"`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ParsePsxnLayoutError {
    /// Unrecognized character in the layout string. Valid characters
    /// are `r`, `p`, `h`, `s`, `q`, `x`, `1` (case-insensitive).
    #[error("unknown PSXN layout character '{0}'")]
    UnknownChar(char),
    /// The string described more than 6 data fields.
    #[error("PSXN layout string has more than 6 data fields")]
    TooManySlots,
}

impl FromStr for PsxnLayout {
    type Err = ParsePsxnLayoutError;

    /// Parse a legacy layout string.
    ///
    /// Recognized characters (case-insensitive):
    ///
    /// | Char | Data field meaning |
    /// | --- | --- |
    /// | `r` | [`PsxnSlot::Roll`] |
    /// | `p` | [`PsxnSlot::Pitch`] |
    /// | `h` | [`PsxnSlot::Heave`] |
    /// | `s` | [`PsxnSlot::RollSineEncoded`] (legacy "rollHippy") |
    /// | `q` | [`PsxnSlot::PitchSineEncoded`] (legacy "pitchHippy") |
    /// | `x` | [`PsxnSlot::Ignored`] |
    /// | `1` | Flag: set [`PsxnLayout::angles_in_degrees`] to `true` |
    ///
    /// The `1` flag may appear anywhere in the string and does not
    /// stand for a data field. Any data field the string does not reach
    /// is [`PsxnSlot::Ignored`].
    #[allow(clippy::indexing_slicing)] // idx is explicitly bounded by `idx >= 6` check
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut slots = [PsxnSlot::Ignored; 6];
        let mut angles_in_degrees = false;
        let mut idx = 0usize;
        for ch in s.chars() {
            if ch == '1' {
                angles_in_degrees = true;
                continue;
            }
            if idx >= 6 {
                return Err(ParsePsxnLayoutError::TooManySlots);
            }
            let slot = match ch {
                'r' | 'R' => PsxnSlot::Roll,
                'p' | 'P' => PsxnSlot::Pitch,
                'h' | 'H' => PsxnSlot::Heave,
                's' | 'S' => PsxnSlot::RollSineEncoded,
                'q' | 'Q' => PsxnSlot::PitchSineEncoded,
                'x' | 'X' => PsxnSlot::Ignored,
                other => return Err(ParsePsxnLayoutError::UnknownChar(other)),
            };
            slots[idx] = slot;
            idx = idx.saturating_add(1);
        }
        Ok(Self {
            slots,
            angles_in_degrees,
        })
    }
}

// ---------------------------------------------------------------------------
// Decoder
// ---------------------------------------------------------------------------

/// Minimum fields the wire format carries: `id, token, data0..data5`.
const PSXN_MIN_FIELDS: usize = 8;

/// Bound on `|cos(pitch)|` at and below which a sine-encoded roll is
/// invalid (gimbal lock). It keeps the decoder from dividing by a cosine
/// that is zero but for rounding, and is reached only within about
/// 0.00006° of ±90°: a pitch of 89.99° still decodes a roll.
const COS_PITCH_MIN: f64 = 1e-6;

/// Radians to degrees. The quotient is the crate's own: the precision of
/// `f64::to_degrees` is not specified, and a decoded angle must not move
/// with the toolchain.
const RAD_TO_DEG: f64 = 180.0 / core::f64::consts::PI;

/// Degrees to radians.
const DEG_TO_RAD: f64 = core::f64::consts::PI / 180.0;

/// Decode a `$PSXN` sentence using the provided layout.
///
/// The layout tells the decoder which quantity each `dataN` data field
/// carries; see [`PsxnLayout`] for the configuration options and
/// [`PsxnData`] for the output shape.
///
/// # Errors
///
/// - [`Nmea0183DecodeError::WrongSentenceType`] if the sentence type is
///   not `PSXN`.
/// - [`Nmea0183DecodeError::NotEnoughFields`] if fewer than 8 fields are
///   present (the wire format always has `id, token, data0..data5`).
///   A data field that is not a number is invalid, not an error.
#[allow(clippy::indexing_slicing)] // field count validated above
pub fn decode_psxn(
    raw: &RawSentence<'_>,
    layout: &PsxnLayout,
) -> Result<PsxnData, Nmea0183DecodeError> {
    super::check_sentence_type(raw, "PSXN")?;
    let f = raw.fields.as_slice();
    if f.len() < PSXN_MIN_FIELDS {
        return Err(Nmea0183DecodeError::NotEnoughFields {
            expected: PSXN_MIN_FIELDS,
            got: f.len(),
        });
    }

    // Field 0: id.
    let id = number(f[0]);

    // Field 1: token — opaque bytes, preserved as an owned Vec so the
    // returned PsxnData is 'static-safe (callers can move it freely).
    let token = if f[1].is_empty() {
        FieldState::NotAvailable
    } else {
        FieldState::Value(f[1].to_vec())
    };

    // Fields 2..8: six data fields, each a number. Collect the state-by-
    // role map from the layout; a role no data field carries stays not
    // available.
    let mut roll_direct = FieldState::NotAvailable;
    let mut pitch_direct = FieldState::NotAvailable;
    let mut heave_m = FieldState::NotAvailable;
    let mut roll_sine = FieldState::NotAvailable;
    let mut pitch_sine = FieldState::NotAvailable;

    for (i, slot) in layout.slots.iter().enumerate() {
        let v: FieldState<f64> = number(f[2 + i]);
        match slot {
            PsxnSlot::Roll => roll_direct = v,
            PsxnSlot::Pitch => pitch_direct = v,
            PsxnSlot::Heave => heave_m = v,
            PsxnSlot::RollSineEncoded => roll_sine = v,
            PsxnSlot::PitchSineEncoded => pitch_sine = v,
            PsxnSlot::Ignored => {}
        }
    }

    // A direct data field is in the unit the layout names. Its number is
    // kept as sent when that unit is degrees, so no rounding is added.
    let direct_to_deg = |angle: f64| {
        if layout.angles_in_degrees {
            angle
        } else {
            angle * RAD_TO_DEG
        }
    };
    let direct_to_rad = |angle: f64| {
        if layout.angles_in_degrees {
            angle * DEG_TO_RAD
        } else {
            angle
        }
    };

    // Resolve pitch first — it's needed to de-encode sine-encoded roll.
    // A direct data field wins unless it is not available; then the
    // sine-encoded data field's state is used. Pitch is resolved twice:
    // radians for `cos` below, degrees for the field. Converting one from
    // the other would add rounding.
    let (pitch_rad, pitch_deg) = match pitch_direct {
        FieldState::NotAvailable => {
            let rad = match pitch_sine {
                FieldState::Value(ps) => asin_or_invalid(-ps),
                other => other,
            };
            (rad, rad.map(|p| p * RAD_TO_DEG))
        }
        direct => (direct.map(direct_to_rad), direct.map(direct_to_deg)),
    };

    // Resolve roll the same way. For the sine-encoded path we need
    // cos(pitch); a pitch that is not a value hands its state to roll.
    let roll_deg = match roll_direct {
        FieldState::NotAvailable => match (roll_sine, pitch_rad) {
            (FieldState::Value(rs), FieldState::Value(p)) => {
                let cp = libm::cos(p);
                if cp.abs() <= COS_PITCH_MIN {
                    // Gimbal lock — can't recover roll from the sine form.
                    FieldState::Invalid(Invalid::Unparsable)
                } else {
                    asin_or_invalid(rs / cp).map(|r| r * RAD_TO_DEG)
                }
            }
            (FieldState::Value(_), pitch) => pitch,
            (other, _) => other,
        },
        direct => direct.map(direct_to_deg),
    };

    Ok(PsxnData {
        id,
        token,
        roll_deg,
        pitch_deg,
        heave_m,
    })
}

/// `asin` of a sine-encoded argument; an argument outside ±1 is no
/// angle, so the field is invalid.
fn asin_or_invalid(arg: f64) -> FieldState<f64> {
    if (-1.0..=1.0).contains(&arg) {
        FieldState::Value(libm::asin(arg))
    } else {
        FieldState::Invalid(Invalid::Unparsable)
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
    use alloc::string::ToString;

    use super::*;
    use crate::testing::{build, parse_raw, unparsable};

    // -----------------------------------------------------------------
    // Envelope-level contract — proprietary, no standard talker
    // -----------------------------------------------------------------

    #[test]
    fn psxn_envelope_has_no_talker() {
        let bytes = build(b"PSXN,10,tok,0.0,0.0,0.0,0,0,0");
        let raw = parse_raw(&bytes);
        assert_eq!(raw.talker, None, "proprietary → no standardized talker");
        assert_eq!(raw.sentence_type, "PSXN");
    }

    // -----------------------------------------------------------------
    // Default layout (rphx) — the legacy-compatible happy path
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_default_layout_yields_roll_pitch_heave_in_degrees() {
        // 0.017453 rad ≈ 1°, 0.034907 rad ≈ 2°, heave = 0.5 m.
        let bytes = build(b"PSXN,10,mytoken,0.017453,0.034907,0.5,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &PsxnLayout::default()).expect("parse");

        assert_eq!(data.id, FieldState::Value(10));
        assert_eq!(data.token, FieldState::Value(b"mytoken".to_vec()));
        assert!((data.roll_deg.value().unwrap() - 1.0).abs() < 0.01);
        assert!((data.pitch_deg.value().unwrap() - 2.0).abs() < 0.01);
        assert!((data.heave_m.value().unwrap() - 0.5).abs() < 0.001);
    }

    // -----------------------------------------------------------------
    // Empty fields → not available across the board
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_radians_to_degrees_is_computed_in_f64_and_is_not_rounded() {
        // 0.5 rad is 28.64788975654116° in `f64`. The same conversion in
        // single precision, widened, is 28.64788818359375.
        let bytes = build(b"PSXN,10,,0.5,-0.5,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &PsxnLayout::default()).expect("parse");
        assert_eq!(data.roll_deg, FieldState::Value(28.647_889_756_541_16));
        assert_eq!(data.pitch_deg, FieldState::Value(-28.647_889_756_541_16));
    }

    #[test]
    fn decode_psxn_all_empty_data_fields_are_not_available() {
        let bytes = build(b"PSXN,,,,,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &PsxnLayout::default()).expect("parse");
        assert_eq!(data.id, FieldState::NotAvailable);
        assert_eq!(data.token, FieldState::NotAvailable);
        assert_eq!(data.roll_deg, FieldState::NotAvailable);
        assert_eq!(data.pitch_deg, FieldState::NotAvailable);
        assert_eq!(data.heave_m, FieldState::NotAvailable);
    }

    #[test]
    fn decode_psxn_every_unreadable_data_field_is_invalid() {
        let bytes = build(b"PSXN,x,tok,x,x,x,x,x,x");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &PsxnLayout::default()).expect("parse");
        assert_eq!(data.id, unparsable());
        assert_eq!(data.token, FieldState::Value(b"tok".to_vec()));
        assert_eq!(data.roll_deg, unparsable());
        assert_eq!(data.pitch_deg, unparsable());
        assert_eq!(data.heave_m, unparsable());
    }

    #[test]
    fn decode_psxn_role_no_data_field_carries_is_not_available() {
        // Layout `rp`: no heave role at all, though data2 has a number.
        let layout: PsxnLayout = "rp".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,0.1,0.2,0.3,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.heave_m, FieldState::NotAvailable);
    }

    // -----------------------------------------------------------------
    // angles_in_degrees: the direct data fields are degrees already
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_direct_roll_and_pitch_take_no_bound() {
        let layout = PsxnLayout {
            angles_in_degrees: true,
            ..PsxnLayout::default()
        };
        let bytes = build(b"PSXN,10,t,999,-181,0.3,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.roll_deg, FieldState::Value(999.0));
        assert_eq!(data.pitch_deg, FieldState::Value(-181.0));
    }

    #[test]
    fn decode_psxn_angles_in_degrees_takes_direct_angles_as_sent() {
        let layout = PsxnLayout {
            angles_in_degrees: true,
            ..PsxnLayout::default()
        };
        let bytes = build(b"PSXN,10,t,7.7,-3.7,0.3,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        // Not multiplied by 180/π: the number on the wire is the field.
        // Neither number comes back from radians as it went: 7.7 returns
        // as 7.699999999999999 and -3.7 as -3.7000000000000006.
        let roll: f64 = 7.7;
        let pitch: f64 = -3.7;
        assert_eq!(data.roll_deg, FieldState::Value(roll));
        assert_eq!(data.pitch_deg, FieldState::Value(pitch));
    }

    #[test]
    fn decode_psxn_angles_in_degrees_converts_a_sine_encoded_pitch_too() {
        // pitch_sine = -sin(30°) = -0.5. The data field is no angle, so the
        // flag does not apply to it: asin gives π/6 and the field holds 30°.
        let layout: PsxnLayout = "q1".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,-0.5,,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!(
            (data.pitch_deg.value().unwrap() - 30.0).abs() < 0.001,
            "got {:?}",
            data.pitch_deg
        );
    }

    #[test]
    fn decode_psxn_angles_in_degrees_de_encodes_roll_with_a_direct_pitch() {
        // Direct pitch 30° and roll_sine = sin(10°) * cos(30°) = 0.150_384.
        // cos must be taken of 30°, not of 30 rad, to recover roll = 10°.
        let layout: PsxnLayout = "ps1".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,30.0,0.150384,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.pitch_deg, FieldState::Value(30.0));
        assert!(
            (data.roll_deg.value().unwrap() - 10.0).abs() < 0.001,
            "got {:?}",
            data.roll_deg
        );
    }

    // -----------------------------------------------------------------
    // Sine-encoded pitch works standalone
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_pitch_sine_encoded_resolves_to_angle() {
        // pitch_sine = -sin(30°) = -0.5. Decoder: pitch = asin(-(-0.5)) = 30°.
        let layout = PsxnLayout {
            slots: [
                PsxnSlot::PitchSineEncoded,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
            ],
            angles_in_degrees: false,
        };
        let bytes = build(b"PSXN,10,,-0.5,,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!(
            (data.pitch_deg.value().unwrap() - 30.0).abs() < 0.1,
            "got {:?}",
            data.pitch_deg
        );
    }

    #[test]
    fn decode_psxn_pitch_sine_outside_unit_range_is_invalid() {
        // |sin(pitch)| can never exceed 1; 1.5 is no angle.
        let layout: PsxnLayout = "q".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,1.5,,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.pitch_deg, FieldState::Invalid(Invalid::Unparsable));
    }

    // -----------------------------------------------------------------
    // Sine-encoded roll alone (no pitch) → not available
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_roll_sine_without_pitch_source_is_not_available() {
        let layout = PsxnLayout {
            slots: [
                PsxnSlot::RollSineEncoded,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
            ],
            angles_in_degrees: false,
        };
        let bytes = build(b"PSXN,10,,0.3,,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.roll_deg, FieldState::NotAvailable);
    }

    #[test]
    fn decode_psxn_roll_sine_with_invalid_pitch_takes_the_pitch_state() {
        let layout: PsxnLayout = "ps".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,abc,0.3,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.pitch_deg, FieldState::Invalid(Invalid::Unparsable));
        assert_eq!(data.roll_deg, FieldState::Invalid(Invalid::Unparsable));
    }

    #[test]
    fn decode_psxn_roll_sine_ratio_outside_unit_range_is_invalid() {
        // pitch = 60° → cos = 0.5; roll_sine 0.6 / 0.5 = 1.2 is no angle.
        let layout: PsxnLayout = "ps".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,1.0471976,0.6,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.roll_deg, FieldState::Invalid(Invalid::Unparsable));
        assert!((data.pitch_deg.value().unwrap() - 60.0).abs() < 0.01);
    }

    // -----------------------------------------------------------------
    // Sine-encoded roll + direct pitch
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_roll_sine_with_pitch_resolves() {
        // pitch=0 → cos(pitch)=1. roll_sine = sin(10°) * 1 ≈ 0.17365.
        let layout = PsxnLayout {
            slots: [
                PsxnSlot::Pitch,
                PsxnSlot::RollSineEncoded,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
            ],
            angles_in_degrees: false,
        };
        let bytes = build(b"PSXN,10,,0.0,0.17365,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!((data.roll_deg.value().unwrap() - 10.0).abs() < 0.1);
        assert_eq!(data.pitch_deg, FieldState::Value(0.0));
    }

    #[test]
    fn decode_psxn_roll_sine_with_a_direct_pitch_in_radians_resolves() {
        // Direct pitch 0.523_599 rad = 30° and roll_sine = sin(10°) * cos(30°)
        // = 0.150_384. Without the flag cos is taken of the number as sent.
        let layout: PsxnLayout = "ps".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,0.523599,0.150384,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!((data.pitch_deg.value().unwrap() - 30.0).abs() < 0.001);
        assert!(
            (data.roll_deg.value().unwrap() - 10.0).abs() < 0.001,
            "got {:?}",
            data.roll_deg
        );
    }

    #[test]
    fn decode_psxn_direct_data_field_wins_over_sine_encoded_unless_not_available() {
        // Layout `rsp`: direct roll 0.1 rad beats the sine-encoded data
        // field; an empty direct data field falls back to it.
        let layout: PsxnLayout = "rsp".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,0.1,0.17365,0.0,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!((data.roll_deg.value().unwrap() - 5.7296).abs() < 0.01);

        let bytes = build(b"PSXN,10,,,0.17365,0.0,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!((data.roll_deg.value().unwrap() - 10.0).abs() < 0.1);
    }

    // -----------------------------------------------------------------
    // Gimbal lock — cos(pitch) ≈ 0 → roll invalid
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_gimbal_lock_makes_sine_roll_invalid() {
        // pitch = π/2 rad = 90°. cos(90°) = 0 → can't recover roll.
        let layout = PsxnLayout {
            slots: [
                PsxnSlot::Pitch,
                PsxnSlot::RollSineEncoded,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
                PsxnSlot::Ignored,
            ],
            angles_in_degrees: false,
        };
        let bytes = build(b"PSXN,10,,1.5707963,0.5,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.roll_deg, FieldState::Invalid(Invalid::Unparsable));
        assert!((data.pitch_deg.value().unwrap() - 90.0).abs() < 0.01);
    }

    #[test]
    fn decode_psxn_gimbal_lock_makes_a_zero_sine_roll_invalid() {
        // pitch = π/2 rad to seven decimals, so cos(pitch) is -7.3e-8. A
        // roll sine of 0.0 over it is -0.0, inside ±1: only the check on
        // cos(pitch) keeps the decoder from reporting a roll of zero.
        let layout: PsxnLayout = "ps".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,1.5707964,0.0,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.roll_deg, FieldState::Invalid(Invalid::Unparsable));
    }

    #[test]
    fn decode_psxn_a_pitch_sine_just_under_one_is_short_of_gimbal_lock() {
        // asin(0.99999999) is 89.9919°, and its cosine, 1.4e-4, is above
        // the bound: the roll decodes. Single precision reads this sine
        // as 1.0, which is a pitch of 90° and no roll.
        let layout: PsxnLayout = "qs".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,-0.99999999,0.0,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!(
            (data.pitch_deg.value().expect("a pitch") - 89.9919).abs() < 1e-4,
            "got {:?}",
            data.pitch_deg
        );
        assert_eq!(data.roll_deg, FieldState::Value(0.0));
    }

    #[test]
    fn decode_psxn_roll_sine_resolves_just_outside_the_gimbal_lock_bound() {
        // pitch = 1.570_794_3 rad, 2e-6 rad short of π/2, so cos(pitch) is
        // about 2e-6: twice the bound. A roll sine of 0.0 is a roll of zero.
        let layout: PsxnLayout = "ps".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,1.5707943,0.0,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.roll_deg, FieldState::Value(0.0));
    }

    #[test]
    fn decode_psxn_roll_sine_resolves_at_a_pitch_of_89_99_degrees() {
        // pitch = 89.99° = 1.570_621_8 rad, so cos(pitch) = 1.745e-4, well
        // above the gimbal-lock bound. roll_sine = sin(10°) * cos(pitch)
        // = 3.030_73e-5. The pitch as sent, to seven decimals, is 6e-9 rad
        // off, which moves the recovered roll by 0.0003°.
        let layout: PsxnLayout = "ps".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,1.5706218,0.0000303073,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!(
            (data.roll_deg.value().expect("a roll") - 10.0).abs() < 0.01,
            "got {:?}",
            data.roll_deg
        );
    }

    #[test]
    fn decode_psxn_roll_sine_resolves_at_a_pitch_of_90_01_degrees() {
        // Past 90° the cosine is negative: pitch = 1.570_970_9 rad, cos(pitch)
        // = -1.745e-4, roll_sine = sin(10°) * cos(pitch) = -3.030_73e-5. The
        // bound is on the size of the cosine, so this decodes too.
        let layout: PsxnLayout = "ps".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,1.5709709,-0.0000303073,,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert!(
            (data.roll_deg.value().expect("a roll") - 10.0).abs() < 0.01,
            "got {:?}",
            data.roll_deg
        );
    }

    // -----------------------------------------------------------------
    // Error paths
    // -----------------------------------------------------------------

    #[test]
    fn decode_psxn_too_few_fields_errors() {
        let bytes = build(b"PSXN,10,tok,1.0,2.0"); // 5 fields, need 8
        let raw = parse_raw(&bytes);
        match decode_psxn(&raw, &PsxnLayout::default()) {
            Err(Nmea0183DecodeError::NotEnoughFields { expected: 8, got }) => {
                assert!(got < 8);
            }
            other => panic!("expected NotEnoughFields, got {other:?}"),
        }
    }

    #[test]
    fn decode_psxn_unparsable_id_is_invalid_and_the_rest_decodes() {
        let bytes = build(b"PSXN,abc,tok,1.0,2.0,3.0,0,0,0");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &PsxnLayout::default()).expect("parse");
        assert_eq!(data.id, FieldState::Invalid(Invalid::Unparsable));
        assert!((data.heave_m.value().unwrap() - 3.0).abs() < 0.001);
    }

    #[test]
    fn decode_psxn_unparsable_data_field_is_invalid_for_its_role_only() {
        // data2 (heave under the default layout) is not a number.
        let bytes = build(b"PSXN,10,tok,1.0,2.0,nan-str,0,0,0");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &PsxnLayout::default()).expect("parse");
        assert_eq!(data.heave_m, FieldState::Invalid(Invalid::Unparsable));
        assert!(data.roll_deg.value().is_some());
        assert!(data.pitch_deg.value().is_some());
    }

    #[test]
    fn decode_psxn_unparsable_direct_roll_is_invalid_even_with_a_sine_data_field() {
        let layout: PsxnLayout = "rsp".parse().expect("layout parse");
        let bytes = build(b"PSXN,10,,abc,0.17365,0.0,,,");
        let raw = parse_raw(&bytes);
        let data = decode_psxn(&raw, &layout).expect("parse");
        assert_eq!(data.roll_deg, FieldState::Invalid(Invalid::Unparsable));
    }

    // -----------------------------------------------------------------
    // Legacy layout-string FromStr
    // -----------------------------------------------------------------

    #[test]
    fn layout_from_str_rphx_matches_default() {
        let parsed: PsxnLayout = "rphx".parse().expect("parse");
        assert_eq!(parsed.slots[0], PsxnSlot::Roll);
        assert_eq!(parsed.slots[1], PsxnSlot::Pitch);
        assert_eq!(parsed.slots[2], PsxnSlot::Heave);
        assert_eq!(parsed.slots[3], PsxnSlot::Ignored);
        assert_eq!(parsed.slots[4], PsxnSlot::Ignored);
        assert_eq!(parsed.slots[5], PsxnSlot::Ignored);
        assert!(!parsed.angles_in_degrees);
        assert_eq!(parsed, PsxnLayout::default());
    }

    #[test]
    fn layout_from_str_flag_1_sets_angles_in_degrees_anywhere_in_string() {
        for s in ["rphx1", "1rphx", "rp1hx"] {
            let parsed: PsxnLayout = s.parse().expect("parse");
            assert!(parsed.angles_in_degrees, "for input {s:?}");
        }
    }

    #[test]
    fn layout_from_str_case_insensitive() {
        let parsed: PsxnLayout = "RPHX".parse().expect("parse");
        assert_eq!(parsed.slots[0], PsxnSlot::Roll);
        assert_eq!(parsed.slots[1], PsxnSlot::Pitch);
    }

    #[test]
    fn layout_from_str_hippy_variants() {
        let parsed: PsxnLayout = "sqhx".parse().expect("parse");
        assert_eq!(parsed.slots[0], PsxnSlot::RollSineEncoded);
        assert_eq!(parsed.slots[1], PsxnSlot::PitchSineEncoded);
        assert_eq!(parsed.slots[2], PsxnSlot::Heave);
    }

    #[test]
    fn layout_from_str_rejects_unknown_char() {
        match "rpz".parse::<PsxnLayout>() {
            Err(ParsePsxnLayoutError::UnknownChar('z')) => {}
            other => panic!("expected UnknownChar('z'), got {other:?}"),
        }
    }

    #[test]
    fn layout_from_str_rejects_more_than_six_data_fields() {
        match "rphxrph".parse::<PsxnLayout>() {
            Err(ParsePsxnLayoutError::TooManySlots) => {}
            other => panic!("expected TooManySlots, got {other:?}"),
        }
    }

    #[test]
    fn layout_from_str_error_for_seven_data_fields_displays_the_count() {
        let error = "rphxrph"
            .parse::<PsxnLayout>()
            .expect_err("seven data fields");
        assert_eq!(
            error.to_string(),
            "PSXN layout string has more than 6 data fields"
        );
    }

    // -----------------------------------------------------------------
    // Top-level dispatcher
    // -----------------------------------------------------------------

    #[test]
    fn top_level_decode_dispatches_psxn_with_default_options() {
        let bytes = build(b"PSXN,10,tok,0.017453,0.0,0.0,,,");
        let raw = parse_raw(&bytes);
        let msg = crate::decode(&raw).expect("dispatcher");
        match msg {
            crate::Nmea0183Message::Psxn(d) => {
                assert_eq!(d.id, FieldState::Value(10));
                assert!((d.roll_deg.value().unwrap() - 1.0).abs() < 0.01);
            }
            other => panic!("expected Psxn, got {other:?}"),
        }
    }

    #[test]
    fn decode_with_custom_layout_applies_the_configured_layout() {
        // Layout `q1`: PitchSineEncoded for `data0`, and the degrees flag.
        let layout: PsxnLayout = "q1".parse().expect("layout parse");
        let opts = crate::DecodeOptions::default().with_psxn_layout(layout);
        // pitch_sine = -sin(30°) = -0.5 → pitch = 30°.
        let bytes = build(b"PSXN,10,tok,-0.5,,,,,");
        let raw = parse_raw(&bytes);
        let msg = crate::decode_with(&raw, &opts).expect("dispatcher");
        match msg {
            crate::Nmea0183Message::Psxn(d) => {
                // The configured layout was used: the default has no
                // sine-encoded data field and would leave pitch not available.
                assert!((d.pitch_deg.value().unwrap() - 30.0).abs() < 0.001);
            }
            other => panic!("expected Psxn, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Comparing the configuration
    // -----------------------------------------------------------------

    #[test]
    fn decode_options_are_equal_when_layout_and_dialect_are() {
        let layout: PsxnLayout = "rph1".parse().expect("layout parse");
        let options = crate::DecodeOptions::default()
            .with_psxn_layout(layout)
            .with_prdid_dialect(crate::PrdidDialect::PitchRollHeading);
        let same = crate::DecodeOptions::default()
            .with_psxn_layout("rph1".parse().expect("layout parse"))
            .with_prdid_dialect(crate::PrdidDialect::PitchRollHeading);

        assert_eq!(options, same);
        assert_ne!(
            options,
            same.clone().with_psxn_layout(PsxnLayout::default())
        );
        assert_ne!(
            options,
            same.with_prdid_dialect(crate::PrdidDialect::RollPitchHeading)
        );
    }

    #[test]
    fn layouts_differ_by_a_slot_and_by_the_degrees_flag() {
        let layout: PsxnLayout = "rph".parse().expect("layout parse");

        assert_eq!(layout, "RPH".parse().expect("layout parse"));
        assert_ne!(layout, "prh".parse().expect("layout parse"));
        assert_ne!(layout, "rph1".parse().expect("layout parse"));
    }

    #[test]
    fn the_configuration_types_can_key_a_hashed_collection() {
        fn key<T: Eq + core::hash::Hash>() {}

        key::<crate::DecodeOptions>();
        key::<PsxnLayout>();
        key::<PsxnSlot>();
        key::<crate::PrdidDialect>();
    }

    #[test]
    fn decode_psxn_fails_another_sentence_type() {
        // A GGA sentence has the eight fields the decoder needs, so only
        // its sentence type can fail it.
        let bytes = build(b"GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,");
        let raw = parse_raw(&bytes);
        assert_eq!(
            decode_psxn(&raw, &PsxnLayout::default()).err(),
            Some(Nmea0183DecodeError::WrongSentenceType {
                expected: "PSXN",
                got: "GGA".into(),
            })
        );
    }
}
