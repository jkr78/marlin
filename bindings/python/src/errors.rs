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
use marlin_nmea_0183::Nmea0183DecodeError as RustNmea0183DecodeError;
use marlin_nmea_envelope::EnvelopeError as RustEnvelopeError;

use crate::field::unsupported_variant;

create_exception!(_core, MarlinError, PyException);
create_exception!(_core, EnvelopeError, MarlinError);
create_exception!(
    _core,
    DecodeError,
    MarlinError,
    "A typed NMEA 0183 decode failed: the sentence has fewer fields than its decoder's floor. The one reason a typed decode fails; a field's value never does, it decodes to a FieldState."
);
create_exception!(_core, AisError, MarlinError);
create_exception!(_core, ReassemblyError, AisError);
create_exception!(
    _core,
    KlvError,
    MarlinError,
    "A KLV decode failed for a fault, a structural defect of the packet: in the framing, the Tag 1 checksum, a repeated Tag 1 or Tag 2, or the mandatory Tag 2 timestamp. A field's value never fails the set, it decodes to a `FieldState`.\n\n`variant` names the fault, as the name of the Rust `KlvDecodeError` variant in snake case. The nine, in no order: `\"bad_checksum\"`, `\"bad_key\"`, `\"bad_timestamp\"` (Tag 2 absent or not 8 bytes), `\"item_overrun\"` (an item runs past the end the outer length declares; the message names its tag), `\"length_overflow\"`, `\"missing_checksum\"` (Tag 1 absent, not the final item, or not 2 bytes), `\"repeated_tag\"` (Tag 1 or Tag 2 more than once; the message names the tag), `\"trailing_bytes\"` (bytes after the end the outer length declares; `decode` takes exactly one packet) and `\"truncated\"`.\n\nA packet with several faults raises one of them, picked by the fault order of `decode`: https://docs.rs/marlin-klv/latest/marlin_klv/fn.decode.html#errors"
);
create_exception!(
    _core,
    KlvEncodeError,
    KlvError,
    "A KLV encode failed: `tag` is in a field state the wire cannot carry (`variant` \"unencodable\", `kind` the state's kind), or holds a value outside the tag's range or NaN (`variant` \"out_of_range\", `kind` None)."
);

/// Register all exceptions on the given module. Called from `lib.rs`.
pub(crate) fn register(py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("MarlinError", py.get_type::<MarlinError>())?;
    m.add("EnvelopeError", py.get_type::<EnvelopeError>())?;
    m.add("DecodeError", py.get_type::<DecodeError>())?;
    m.add("AisError", py.get_type::<AisError>())?;
    m.add("ReassemblyError", py.get_type::<ReassemblyError>())?;
    m.add("KlvError", py.get_type::<KlvError>())?;
    m.add("KlvEncodeError", py.get_type::<KlvEncodeError>())?;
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

/// Convert a marlin-nmea-0183 `Nmea0183DecodeError` into a `DecodeError` (Py).
pub(crate) fn decode_err(err: RustNmea0183DecodeError) -> PyErr {
    match err {
        RustNmea0183DecodeError::NotEnoughFields { .. } => DecodeError::new_err(err.to_string()),
        _ => unsupported_variant("Nmea0183DecodeError", &err),
    }
}

/// Convert a marlin-ais `AisError` into the appropriate Py exception.
/// Reassembly-related variants map to `ReassemblyError`; the other known
/// variants to `AisError`. Envelope-wrapped failures preserve `__cause__`.
pub(crate) fn ais_err(py: Python<'_>, err: RustAisError) -> PyErr {
    use marlin_ais::AisError::{
        Envelope, InvalidArmorChar, InvalidFillBits, MalformedWrapper, NotAnAisSentence,
        PayloadTooLong, PayloadTooShort, ReassemblyDiscarded, ReassemblyOutOfOrder,
    };
    let msg = err.to_string();
    match err {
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
        NotAnAisSentence | MalformedWrapper | InvalidArmorChar(_) | InvalidFillBits(_)
        | PayloadTooShort | PayloadTooLong => AisError::new_err(msg),
        other => unsupported_variant("AisError", &other),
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
