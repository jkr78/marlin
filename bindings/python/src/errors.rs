//! Python exception hierarchy for marlin errors.
//!
//! The exceptions are created at the `_core` top-level module by
//! `create_exception!`, then re-bound in each submodule's `__init__.py`
//! (the pure-Python layer) so that `from marlin.ais import AisError`
//! works as expected.
//!
//! Every Rust error enum is `#[non_exhaustive]`. A converter names the
//! variants it knows; any other is an unsupported variant, a bug in these
//! bindings, and converts to the `RuntimeError` of `unsupported_variant`,
//! never to a `MarlinError` a caller would handle as bad input.

use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;

use marlin_ais::AisError as RustAisError;
use marlin_klv::KlvDecodeError as RustKlvDecodeError;
use marlin_klv::KlvEncodeError as RustKlvEncodeError;
use marlin_klv::KlvSplitError as RustKlvSplitError;
use marlin_nmea_0183::Nmea0183DecodeError as RustNmea0183DecodeError;
use marlin_nmea_envelope::EnvelopeError as RustEnvelopeError;
use marlin_nmea_envelope::EnvelopeGroupError as RustEnvelopeGroupError;

use crate::field::unsupported_variant;

create_exception!(_core, MarlinError, PyException);
create_exception!(_core, EnvelopeError, MarlinError);
create_exception!(
    _core,
    EnvelopeGroupError,
    MarlinError,
    "A line cannot join the TAG block group its `g:` field claims. Raised by `TagBlockGroupAssembler.feed`, and by `grouping()` on a `TagBlock` or a `TagBlocks`. It is no `EnvelopeError`: no parser raises it.\n\n`variant` says why: `\"invalid_grouping\"` (the `g:` field is not three whole numbers below 2**32 joined by hyphens, with the line number from 1 to the total), `\"line_out_of_order\"` (the line is not the one its group expects next, or it is not a first line and no group is open on its group code) or `\"too_many_lines\"` (a first line gives a total above the assembler's `max_lines`).\n\n`total` and `max_lines` are the total the line gave and the limit for `\"too_many_lines\"`, and `None` for the other two."
);
create_exception!(
    _core,
    DecodeError,
    MarlinError,
    "A typed NMEA 0183 decode failed: the sentence has fewer fields than its decoder's floor. The one reason a typed decode fails; a field's value never does, it decodes to a FieldState."
);
create_exception!(
    _core,
    AisError,
    MarlinError,
    "An AIS decode failed for a structural reason: the envelope, the AIVDM wrapper, the armor, a payload length outside its type's layout, or reassembly. `variant` names the reason. A payload-length failure also carries `msg_type`, `total_bits` and `floor_bits` (\"payload_below_floor\") or `ceiling_bits` (\"payload_above_ceiling\"); an attribute that does not apply is None."
);
create_exception!(
    _core,
    ReassemblyError,
    AisError,
    "Multi-sentence reassembly failed: a fragment out of order (`variant` \"reassembly_out_of_order\") or a partial message that timed out (`variant` \"reassembly_timeout\")."
);
create_exception!(
    _core,
    KlvError,
    MarlinError,
    "A KLV decode failed for a fault, a structural defect of the packet: in the framing, the Tag 1 checksum, a repeated Tag 1 or Tag 2, or the mandatory Tag 2 timestamp. A field's value never fails the set, it decodes to a `FieldState`.\n\n`variant` names the fault, as the name of the Rust `KlvDecodeError` variant in snake case. The nine, in no order: `\"bad_checksum\"`, `\"bad_key\"`, `\"bad_timestamp\"` (Tag 2 absent or not 8 bytes), `\"item_overrun\"` (an item runs past the end the outer length declares; the message names its tag), `\"length_overflow\"`, `\"missing_checksum\"` (Tag 1 absent, not the final item, or not 2 bytes), `\"repeated_tag\"` (Tag 1 or Tag 2 more than once; the message names the tag), `\"trailing_bytes\"` (bytes after the end the outer length declares; `decode` takes exactly one packet) and `\"truncated\"`.\n\nA packet with several faults raises one of them, picked by the fault order of `decode`: https://docs.rs/marlin-klv/latest/marlin_klv/fn.decode.html#errors\n\n`KlvEncodeError` and `KlvSplitError` are subclasses with `variant` strings of their own. A `KlvSplitError` has a `\"truncated\"` and a `\"length_overflow\"` too, and there they are about a buffer, not a packet."
);
create_exception!(
    _core,
    KlvEncodeError,
    KlvError,
    "A KLV encode failed: `tag` is in a field state the wire cannot carry (`variant` \"unencodable\", `kind` the state's kind), or holds a value outside the tag's range or NaN (`variant` \"out_of_range\", `kind` None)."
);
create_exception!(
    _core,
    KlvSplitError,
    KlvError,
    "Bytes of a buffer that `marlin.klv.packets` could not frame as a packet. Raised by strict iteration; lenient iteration skips them.\n\n`offset` is where the bytes start in the buffer and `count` is how many there are; iterating on resumes after them. `variant` says why: `\"not_a_key\"` (they do not begin with `06 0E 2B 34`, the four bytes every key begins with), `\"truncated\"` (a key that the buffer ends before the end of: the packet is cut short or its outer length is wrong) or `\"length_overflow\"` (a key whose outer length is the indefinite form or too large).\n\nA `\"truncated\"` runs to the next whole packet, or to the end of the buffer when there is none. A caller that reads a stream in chunks stops at the first `\"truncated\"` and carries `data[offset:]` over to the next chunk: the packet there may only be cut short, and what iterating on finds after its key may be bytes of its value."
);

/// Register all exceptions on the given module. Called from `lib.rs`.
pub(crate) fn register(py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("MarlinError", py.get_type::<MarlinError>())?;
    m.add("EnvelopeError", py.get_type::<EnvelopeError>())?;
    m.add("EnvelopeGroupError", py.get_type::<EnvelopeGroupError>())?;
    m.add("DecodeError", py.get_type::<DecodeError>())?;
    m.add("AisError", py.get_type::<AisError>())?;
    m.add("ReassemblyError", py.get_type::<ReassemblyError>())?;
    m.add("KlvError", py.get_type::<KlvError>())?;
    m.add("KlvEncodeError", py.get_type::<KlvEncodeError>())?;
    m.add("KlvSplitError", py.get_type::<KlvSplitError>())?;
    Ok(())
}

/// Convert a marlin-nmea-envelope `EnvelopeError` into the Python
/// `EnvelopeError` with a `variant` attribute set to a stable snake-case tag.
pub(crate) fn envelope_err(py: Python<'_>, err: RustEnvelopeError) -> PyErr {
    let Some(variant) = envelope_variant(&err) else {
        return unsupported_variant("EnvelopeError", &err);
    };
    let pyerr = EnvelopeError::new_err(err.to_string());
    // `setattr` on a freshly-constructed PyException with a static-str key
    // and value cannot fail in practice (no Python-level __setattr__ hook,
    // no allocation path that can fail meaningfully). Discarding the
    // Result keeps the converter infallible for callers.
    let _ = pyerr.value(py).setattr("variant", variant);
    pyerr
}

/// The `variant` tag of an envelope error, `None` for an unsupported
/// variant.
fn envelope_variant(err: &RustEnvelopeError) -> Option<&'static str> {
    Some(match err {
        RustEnvelopeError::MissingStartDelimiter => "missing_start_delimiter",
        RustEnvelopeError::MissingChecksumDelimiter => "missing_checksum_delimiter",
        RustEnvelopeError::InvalidChecksumDigits => "invalid_checksum_digits",
        RustEnvelopeError::ChecksumMismatch { .. } => "checksum_mismatch",
        RustEnvelopeError::InvalidUtf8InSentenceType => "invalid_utf8_in_sentence_type",
        RustEnvelopeError::TalkerTooShort => "talker_too_short",
        RustEnvelopeError::MalformedTagBlock => "malformed_tag_block",
        RustEnvelopeError::BufferOverflow => "buffer_overflow",
        _ => return None,
    })
}

/// Convert a marlin-nmea-envelope `EnvelopeGroupError` into the Python
/// `EnvelopeGroupError`, with `variant` set to a stable snake-case tag and
/// `total` and `max_lines` set for a total above the limit, `None`
/// otherwise.
pub(crate) fn envelope_group_err(py: Python<'_>, err: RustEnvelopeGroupError) -> PyErr {
    let (variant, limits) = match &err {
        RustEnvelopeGroupError::InvalidGrouping => ("invalid_grouping", None),
        RustEnvelopeGroupError::LineOutOfOrder => ("line_out_of_order", None),
        RustEnvelopeGroupError::TooManyLines { total, max_lines } => {
            ("too_many_lines", Some((*total, *max_lines)))
        }
        _ => return unsupported_variant("EnvelopeGroupError", &err),
    };
    let pyerr = EnvelopeGroupError::new_err(err.to_string());
    // As in `envelope_err`: `setattr` on a new exception cannot fail in
    // practice, and discarding the Result keeps the converter infallible.
    let value = pyerr.value(py);
    let _ = value.setattr("variant", variant);
    let _ = value.setattr("total", limits.map(|(total, _)| total));
    let _ = value.setattr("max_lines", limits.map(|(_, max_lines)| max_lines));
    pyerr
}

/// Convert a marlin-nmea-0183 `Nmea0183DecodeError` into a `DecodeError` (Py).
pub(crate) fn decode_err(err: RustNmea0183DecodeError) -> PyErr {
    match err {
        RustNmea0183DecodeError::NotEnoughFields { .. } => DecodeError::new_err(err.to_string()),
        _ => unsupported_variant("Nmea0183DecodeError", &err),
    }
}

/// Convert a marlin-ais `AisError` into the appropriate Py exception.
/// Reassembly-related variants map to `ReassemblyError`; the other known
/// variants to `AisError`. Every one carries the `variant`, `msg_type`,
/// `total_bits`, `floor_bits` and `ceiling_bits` attributes, `None` where
/// they do not apply. Envelope-wrapped failures preserve `__cause__`.
pub(crate) fn ais_err(py: Python<'_>, err: RustAisError) -> PyErr {
    use marlin_ais::AisError::{
        Envelope, InvalidArmorChar, InvalidFillBits, MalformedWrapper, NotAnAisSentence,
        PayloadAboveCeiling, PayloadBelowFloor, PayloadTooLong, PayloadTooShort,
        ReassemblyDiscarded, ReassemblyOutOfOrder,
    };
    let details = AisErrorDetails::of(&err);
    let msg = err.to_string();
    let pyerr = match err {
        ReassemblyDiscarded(_) | ReassemblyOutOfOrder => ReassemblyError::new_err(msg),
        Envelope(inner) => {
            // An unsupported envelope variant is raised as it is. As the
            // cause of an `AisError` it would pass for bad input.
            if envelope_variant(&inner).is_none() {
                return envelope_err(py, inner);
            }
            let pyerr = AisError::new_err(msg);
            let cause = envelope_err(py, inner);
            // Same setattr-infallibility rationale as envelope_err above.
            let _ = pyerr.value(py).setattr("__cause__", cause.value(py));
            pyerr
        }
        NotAnAisSentence
        | MalformedWrapper
        | InvalidArmorChar(_)
        | InvalidFillBits(_)
        | PayloadTooShort
        | PayloadTooLong
        | PayloadBelowFloor { .. }
        | PayloadAboveCeiling { .. } => AisError::new_err(msg),
        other => return unsupported_variant("AisError", &other),
    };
    // Same setattr-infallibility rationale as envelope_err above.
    let value = pyerr.value(py);
    let _ = value.setattr("variant", details.variant);
    let _ = value.setattr("msg_type", details.msg_type);
    let _ = value.setattr("total_bits", details.total_bits);
    let _ = value.setattr("floor_bits", details.floor_bits);
    let _ = value.setattr("ceiling_bits", details.ceiling_bits);
    pyerr
}

/// The attributes of a Python `AisError`: a stable snake-case tag for the
/// variant, and the payload-length fields of the variants that have them.
#[derive(Default)]
struct AisErrorDetails {
    variant: &'static str,
    msg_type: Option<u8>,
    total_bits: Option<u16>,
    floor_bits: Option<u16>,
    ceiling_bits: Option<u16>,
}

impl AisErrorDetails {
    /// A variant with no payload-length fields. `AisError` is
    /// `#[non_exhaustive]`; a variant these bindings do not know is
    /// `"other"`, as in `klv_err`.
    fn tag(variant: &'static str) -> Self {
        Self {
            variant,
            ..Self::default()
        }
    }

    fn of(err: &RustAisError) -> Self {
        match *err {
            RustAisError::PayloadBelowFloor {
                msg_type,
                floor_bits,
                total_bits,
            } => Self {
                variant: "payload_below_floor",
                msg_type: Some(msg_type),
                total_bits: Some(total_bits),
                floor_bits: Some(floor_bits),
                ceiling_bits: None,
            },
            RustAisError::PayloadAboveCeiling {
                msg_type,
                ceiling_bits,
                total_bits,
            } => Self {
                variant: "payload_above_ceiling",
                msg_type: Some(msg_type),
                total_bits: Some(total_bits),
                floor_bits: None,
                ceiling_bits: Some(ceiling_bits),
            },
            RustAisError::Envelope(_) => Self::tag("envelope"),
            RustAisError::NotAnAisSentence => Self::tag("not_an_ais_sentence"),
            RustAisError::MalformedWrapper => Self::tag("malformed_wrapper"),
            RustAisError::InvalidArmorChar(_) => Self::tag("invalid_armor_char"),
            RustAisError::InvalidFillBits(_) => Self::tag("invalid_fill_bits"),
            RustAisError::PayloadTooShort => Self::tag("payload_too_short"),
            RustAisError::PayloadTooLong => Self::tag("payload_too_long"),
            RustAisError::ReassemblyOutOfOrder => Self::tag("reassembly_out_of_order"),
            RustAisError::ReassemblyDiscarded(_) => Self::tag("reassembly_discarded"),
            _ => Self::tag("other"),
        }
    }
}

/// Convert a marlin-klv `KlvDecodeError` into a `KlvError` with a `variant`
/// attribute set to a stable snake-case tag.
pub(crate) fn klv_err(py: Python<'_>, err: RustKlvDecodeError) -> PyErr {
    let variant = match err {
        RustKlvDecodeError::Truncated { .. } => "truncated",
        RustKlvDecodeError::LengthOverflow => "length_overflow",
        RustKlvDecodeError::TrailingBytes { .. } => "trailing_bytes",
        RustKlvDecodeError::ItemOverrun { .. } => "item_overrun",
        RustKlvDecodeError::BadChecksum { .. } => "bad_checksum",
        RustKlvDecodeError::MissingChecksum => "missing_checksum",
        RustKlvDecodeError::RepeatedTag { .. } => "repeated_tag",
        RustKlvDecodeError::BadTimestamp => "bad_timestamp",
        RustKlvDecodeError::BadKey => "bad_key",
        _ => return unsupported_variant("KlvDecodeError", &err),
    };
    let pyerr = KlvError::new_err(err.to_string());
    // Same setattr-infallibility rationale as envelope_err above.
    let _ = pyerr.value(py).setattr("variant", variant);
    pyerr
}

/// Convert a marlin-klv `KlvEncodeError` into the Python `KlvEncodeError` with
/// `variant`, `tag` and `kind` attributes.
pub(crate) fn klv_encode_err(py: Python<'_>, err: RustKlvEncodeError) -> PyErr {
    let (variant, tag, kind) = match err {
        RustKlvEncodeError::Unencodable { tag, kind } => ("unencodable", tag, Some(kind.name())),
        RustKlvEncodeError::OutOfRange { tag } => ("out_of_range", tag, None),
        _ => return unsupported_variant("KlvEncodeError", &err),
    };
    let pyerr = KlvEncodeError::new_err(err.to_string());
    // Same setattr-infallibility rationale as envelope_err above.
    let value = pyerr.value(py);
    let _ = value.setattr("variant", variant);
    let _ = value.setattr("tag", tag);
    let _ = value.setattr("kind", kind);
    pyerr
}

/// Convert a marlin-klv `KlvSplitError` into the Python `KlvSplitError` with
/// `variant`, `offset` and `count` attributes.
pub(crate) fn klv_split_err(py: Python<'_>, err: &RustKlvSplitError) -> PyErr {
    let variant = match err {
        RustKlvSplitError::NotAKey { .. } => "not_a_key",
        RustKlvSplitError::Truncated { .. } => "truncated",
        RustKlvSplitError::LengthOverflow { .. } => "length_overflow",
        _ => return unsupported_variant("KlvSplitError", err),
    };
    let pyerr = KlvSplitError::new_err(err.to_string());
    // Same setattr-infallibility rationale as envelope_err above.
    let value = pyerr.value(py);
    let _ = value.setattr("variant", variant);
    let _ = value.setattr("offset", err.offset());
    let _ = value.setattr("count", err.count());
    pyerr
}
