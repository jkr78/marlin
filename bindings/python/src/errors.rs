//! Python exception hierarchy for marlin errors.
//!
//! `register` adds the exceptions to the `_core` extension module, and
//! the `__init__.py` of the package and of each submodule (the
//! pure-Python layer) binds its own again, so that
//! `from marlin.ais import AisError` works. The first
//! argument of each `create_exception!` is the module that exports the
//! class, which becomes its `__module__`: a traceback prints it, and
//! `pickle` imports the class by it.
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

use crate::ais::PyDiscardedPartial;
use crate::envelope::PyDiscardedGroup;
use crate::field::unsupported_variant;

create_exception!(
    marlin,
    MarlinError,
    PyException,
    "Base class of every exception marlin defines. The bindings raise a subclass, never this class itself; catch it to handle them all. Lenient iteration over a parser or over `marlin.klv.packets` skips it, and strict iteration raises it.\n\nA `RuntimeError` that names an unsupported variant is not one: it reports a bug in the bindings, never bad input."
);
create_exception!(
    marlin.envelope,
    EnvelopeError,
    MarlinError,
    "A line could not be framed as a sentence, or the checksum of its sentence did not verify. Raised by `parse`, `parse_line`, `OneShotParser`, `StreamingParser` and `Nmea0183Parser`. An `AisParser` raises an `AisError` with this as its cause.\n\n`variant` says why: `\"missing_start_delimiter\"` (the input does not begin with `$`, `!` or a TAG block; `parse` raises it for input with no sentence too, and `parse_line` for blank input; a streaming parser skips such bytes and never raises it), `\"missing_checksum_delimiter\"` (the sentence ends before its `*`; `ChecksumPolicy.OPTIONAL` says when a parser yields such a sentence), `\"invalid_checksum_digits\"` (what follows the `*` is not two hex digits), `\"checksum_mismatch\"` (the checksum sent is not the one computed from the sentence; the message gives both), `\"invalid_utf8_in_sentence_type\"` (the sentence type is not UTF-8), `\"talker_too_short\"` (the address of the sentence, what stands before its first comma, has fewer than two bytes), `\"malformed_tag_block\"` (a TAG block is malformed or unclosed, or something other than a sentence, a line end or another TAG block follows it; a line end after a TAG block must end the input, except in a streaming parser) or `\"line_too_long\"` (a line ran past the maximum line length, the `max_line_len` of a streaming parser; only a streaming parser raises it)."
);
create_exception!(
    marlin.envelope,
    EnvelopeGroupError,
    MarlinError,
    "A line cannot join the TAG block group its `g:` field claims. Raised by `TagBlockGroupAssembler.feed`, and by `grouping()` on a `TagBlock` or a `TagBlocks`. Raised by `AisParser.next_tagged_message` and `AisParser.tagged(strict=True)` too, for a line of the feed, which is then not decoded. It is no `EnvelopeError`: no parser of `marlin.envelope` raises it.\n\n`variant` says why: `\"invalid_grouping\"` (the `g:` field is not three whole numbers below 2**32 joined by hyphens, with the line number from 1 to the total), `\"line_out_of_order\"` (the line is not the one its group expects next, or it is not a first line and no group is open on its group code; a first line is never out of order) or `\"too_many_lines\"` (a first line gives a total above the assembler's `max_lines`, which is `max_group_lines` on an `AisParser`).\n\n`total` and `max_lines` are the total the line gave and the limit for `\"too_many_lines\"`, and `None` for the other two."
);
create_exception!(
    marlin.nmea,
    Nmea0183DecodeError,
    MarlinError,
    "A typed NMEA 0183 decode failed for a fault, a structural defect of the sentence. A field's value never fails one, it decodes to a `FieldState`.\n\n`variant` says why: `\"not_enough_fields\"` (the sentence has fewer fields than its decoder's floor) or `\"wrong_sentence_type\"` (a sentence decoder such as `decode_gga` was given a sentence of another sentence type). `decode`, `decode_with` and `Nmea0183Parser` pick the sentence decoder by the sentence type and never raise the second.\n\nA sentence with both faults raises one of them, picked by the fault order of the Rust type: https://docs.rs/marlin-nmea-0183/latest/marlin_nmea_0183/enum.Nmea0183DecodeError.html"
);
create_exception!(
    marlin.ais,
    AisError,
    MarlinError,
    "A sentence could not be decoded as an AIS message. Raised by an\n`AisParser`: the sentence is not an AIS sentence (it does not begin\nwith `!`, or its sentence type is not `VDM` or `VDO`), the fields\naround its payload are malformed, the payload has a character outside\nthe armor alphabet, the fill-bits count is above 5, or the payload\nlength is outside the layout of its message type.\n\nAn envelope failure is an `AisError` too, with the `EnvelopeError` as\nits `__cause__`.\n\n`variant` names the fault: `\"envelope\"`, `\"not_an_ais_sentence\"`,\n`\"malformed_wrapper\"`, `\"invalid_armor_char\"`, `\"invalid_fill_bits\"`,\n`\"payload_too_short\"`, `\"payload_below_floor\"`,\n`\"payload_above_ceiling\"`, `\"reassembly_out_of_order\"`,\n`\"reassembly_discarded\"` or `\"group_discarded\"`.\n\n`\"payload_below_floor\"` sets `msg_type`, `total_bits` and\n`floor_bits`, and `\"payload_above_ceiling\"` sets `msg_type`,\n`total_bits` and `ceiling_bits`. An attribute that does not apply is\n`None`.\n\n`ReassemblyError` and `GroupDiscardedError` are its subclasses, so\ncatching it catches them."
);
create_exception!(
    marlin.ais,
    ReassemblyError,
    AisError,
    "Reassembly could not place a fragment, or discarded a partial before it completed. Raised by an `AisParser`: as this class for a fragment out of order, and as a `PartialDiscardedError`, its subclass, once for each partial the reassembler discards. Catching it catches both.\n\nA fragment out of order that finds a partial open on its channel and sequential id raises twice, for the fragment and for the partial it discards.\n\nIt is no `GroupDiscardedError`: that one is for a TAG block group, which links lines."
);
create_exception!(
    marlin.ais,
    PartialDiscardedError,
    ReassemblyError,
    "The reassembler discarded a partial before it completed, and none of its fragments was decoded. Raised by an `AisParser`, once for each partial it discards.\n\n`partial` is the discard record, a `DiscardedPartial`: its `cause`, how many fragments the partial held, its channel and its sequential id. The message names the cause and the count too.\n\nIt speaks for the partial alone: a fragment out of order raises a `ReassemblyError` of its own.\n\nOne that the bindings raise cannot be pickled: its `partial` is a `DiscardedPartial`, and no binding class pickles."
);
create_exception!(
    marlin.ais,
    GroupDiscardedError,
    AisError,
    "An open TAG block group was discarded before it completed, and none of its lines was decoded. Raised by `AisParser.next_tagged_message` and `AisParser.tagged(strict=True)`, once for each group the parser discards.\n\n`group` is the discard record, a `marlin.envelope.DiscardedGroup`: its `cause`, its group code and the lines the group held.\n\nIt is no `ReassemblyError`: reassembly joins the fragments of a message, and a TAG block group links lines.\n\nOne that the bindings raise cannot be pickled: its `group` is a `marlin.envelope.DiscardedGroup`, and no binding class pickles."
);
create_exception!(
    marlin.klv,
    KlvError,
    MarlinError,
    "Base class of the KLV errors: `KlvDecodeError` (`decode`, `precision_timestamp_us`), `KlvEncodeError` (`encode`) and `KlvSplitError` (strict iteration over `packets`). The bindings raise one of the three, never this class itself; catch it to handle all three. `variant` is a string of the class raised, and each class lists its own."
);
create_exception!(
    marlin.klv,
    KlvDecodeError,
    KlvError,
    "A KLV decode failed for a fault, a structural defect of the packet: in the framing, the Tag 1 checksum, a repeated Tag 1 or Tag 2, or the mandatory Tag 2 timestamp. A field's value never fails the set, it decodes to a `FieldState`.\n\n`variant` names the fault, as the name of the Rust `KlvDecodeError` variant in snake case. The ten, in no order: `\"bad_checksum\"`, `\"bad_key\"`, `\"bad_tag\"` (the tag of an item has a leading `0x80` byte or is above 2**32 - 1), `\"bad_timestamp\"` (Tag 2 absent or not 8 bytes), `\"item_overrun\"` (an item runs past the end the outer length declares; the message names its tag, unless that end falls inside the tag), `\"length_overflow\"`, `\"missing_checksum\"` (Tag 1 absent, not the final item, or not 2 bytes), `\"repeated_tag\"` (Tag 1 or Tag 2 more than once; the message names the tag), `\"trailing_bytes\"` (bytes after the end the outer length declares; `decode` takes exactly one packet) and `\"truncated\"`.\n\nA packet with several faults raises one of them, picked by the fault order of `decode`: https://docs.rs/marlin-klv/latest/marlin_klv/fn.decode.html#errors\n\nA `KlvSplitError` has a `\"truncated\"` and a `\"length_overflow\"` too, and there they are about a buffer, not a packet."
);
create_exception!(
    marlin.klv,
    KlvEncodeError,
    KlvError,
    "A KLV encode failed: `tag` is in a field state the wire cannot carry (`variant` `\"unencodable\"`, `kind` the state's kind such as `\"at_least\"`), or holds a value outside the tag's range or NaN (`variant` `\"out_of_range\"`, `kind` `None`)."
);
create_exception!(
    marlin.klv,
    KlvSplitError,
    KlvError,
    "Bytes of a buffer that `marlin.klv.packets` could not frame as a packet. Raised by strict iteration; lenient iteration skips them.\n\n`offset` is where the bytes start in the buffer and `count` is how many there are; iterating on resumes after them. `variant` says why: `\"not_a_key\"` (they do not begin with `06 0E 2B 34`, the four bytes every key begins with), `\"truncated\"` (a key that the buffer ends before the end of: the packet is cut short or its outer length is wrong) or `\"length_overflow\"` (a key whose outer length is the indefinite form or too large).\n\nA `\"truncated\"` runs to the next whole packet, or to the end of the buffer when there is none. A caller that reads a stream in chunks stops at the first `\"truncated\"` and carries `data[offset:]` over to the next chunk: the packet there may only be cut short, and what iterating on finds after its key may be bytes of its value."
);

/// Register all exceptions on the given module. Called from `lib.rs`.
pub(crate) fn register(py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("MarlinError", py.get_type::<MarlinError>())?;
    m.add("EnvelopeError", py.get_type::<EnvelopeError>())?;
    m.add("EnvelopeGroupError", py.get_type::<EnvelopeGroupError>())?;
    m.add("Nmea0183DecodeError", py.get_type::<Nmea0183DecodeError>())?;
    m.add("AisError", py.get_type::<AisError>())?;
    m.add("ReassemblyError", py.get_type::<ReassemblyError>())?;
    m.add(
        "PartialDiscardedError",
        py.get_type::<PartialDiscardedError>(),
    )?;
    m.add("GroupDiscardedError", py.get_type::<GroupDiscardedError>())?;
    m.add("KlvError", py.get_type::<KlvError>())?;
    m.add("KlvDecodeError", py.get_type::<KlvDecodeError>())?;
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
        RustEnvelopeError::LineTooLong { .. } => "line_too_long",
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
        RustEnvelopeGroupError::TooManyLines {
            total, max_lines, ..
        } => ("too_many_lines", Some((*total, *max_lines))),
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

/// Convert a marlin-nmea-0183 `Nmea0183DecodeError` into the Python
/// `Nmea0183DecodeError` with a `variant` attribute.
pub(crate) fn nmea0183_decode_err(py: Python<'_>, err: RustNmea0183DecodeError) -> PyErr {
    let variant = match err {
        RustNmea0183DecodeError::NotEnoughFields { .. } => "not_enough_fields",
        RustNmea0183DecodeError::WrongSentenceType { .. } => "wrong_sentence_type",
        _ => return unsupported_variant("Nmea0183DecodeError", &err),
    };
    let pyerr = Nmea0183DecodeError::new_err(err.to_string());
    // Same setattr-infallibility rationale as envelope_err above.
    let _ = pyerr.value(py).setattr("variant", variant);
    pyerr
}

/// Convert a marlin-ais `AisError` into the appropriate Py exception.
/// A fragment out of order maps to `ReassemblyError` and a discarded
/// partial to its subclass `PartialDiscardedError`, whose `partial` is
/// the record; the other known variants map to `AisError`.
/// Envelope-wrapped failures preserve `__cause__`.
///
/// A discarded partial whose cause these bindings do not know is an
/// unsupported variant: the cause is checked before the exception is
/// made, so it never passes for a `PartialDiscardedError`.
///
/// The errors of a TAG block group, which only the tagged pull yields:
/// a line that cannot join its group is the `EnvelopeGroupError`
/// that `TagBlockGroupAssembler.feed` raises for it, and a discarded
/// group is a `GroupDiscardedError` whose `group` is the record.
///
/// Every exception of this function's own classes carries the `variant`,
/// `msg_type`, `total_bits`, `floor_bits` and `ceiling_bits` attributes,
/// `None` where they do not apply.
pub(crate) fn ais_err(py: Python<'_>, err: RustAisError) -> PyErr {
    use marlin_ais::AisError::{
        Envelope, Group, GroupDiscarded, InvalidArmorChar, InvalidFillBits, MalformedWrapper,
        NotAnAisSentence, PayloadAboveCeiling, PayloadBelowFloor, PayloadTooLong, PayloadTooShort,
        ReassemblyDiscarded, ReassemblyOutOfOrder, WrongMessageType, WrongPartNumber,
    };
    let details = AisErrorDetails::of(&err);
    let msg = err.to_string();
    let pyerr = match err {
        ReassemblyOutOfOrder => ReassemblyError::new_err(msg),
        ReassemblyDiscarded(record) => {
            let Some(partial) = PyDiscardedPartial::from_rust(record) else {
                return unsupported_variant("DiscardCause", &record.cause);
            };
            let partial = match Py::new(py, partial) {
                Ok(partial) => partial,
                Err(e) => return e,
            };
            let pyerr = PartialDiscardedError::new_err(msg);
            // Same setattr-infallibility rationale as envelope_err above.
            let _ = pyerr.value(py).setattr("partial", partial);
            pyerr
        }
        Group(inner) => return envelope_group_err(py, inner),
        GroupDiscarded(record) => {
            let group = match Py::new(py, PyDiscardedGroup::from_rust(*record)) {
                Ok(group) => group,
                Err(e) => return e,
            };
            let pyerr = GroupDiscardedError::new_err(msg);
            // Same setattr-infallibility rationale as envelope_err above.
            let _ = pyerr.value(py).setattr("group", group);
            pyerr
        }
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
        // The last two come from a body decoder called directly, which
        // these bindings never do: the dispatcher picks the decoder by
        // the number the decoder compares.
        NotAnAisSentence
        | MalformedWrapper
        | InvalidArmorChar(_)
        | InvalidFillBits(_)
        | PayloadTooShort
        | PayloadTooLong
        | WrongMessageType { .. }
        | WrongPartNumber { .. }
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
    /// A variant with no payload-length fields. A variant these bindings
    /// do not know never reaches Python: `ais_err` raises
    /// `unsupported_variant` for it.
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
                ..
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
                ..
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
            RustAisError::GroupDiscarded(_) => Self::tag("group_discarded"),
            RustAisError::WrongMessageType { .. } => Self::tag("wrong_message_type"),
            RustAisError::WrongPartNumber { .. } => Self::tag("wrong_part_number"),
            // `ais_err` raises another exception for a group error and for
            // a variant unknown here.
            _ => Self::tag("unknown"),
        }
    }
}

/// Convert a marlin-klv `KlvDecodeError` into the Python `KlvDecodeError` with
/// a `variant` attribute.
pub(crate) fn klv_decode_err(py: Python<'_>, err: RustKlvDecodeError) -> PyErr {
    let variant = match err {
        RustKlvDecodeError::Truncated { .. } => "truncated",
        RustKlvDecodeError::LengthOverflow => "length_overflow",
        RustKlvDecodeError::TrailingBytes { .. } => "trailing_bytes",
        RustKlvDecodeError::ItemOverrun { .. } => "item_overrun",
        RustKlvDecodeError::BadTag { .. } => "bad_tag",
        RustKlvDecodeError::BadChecksum { .. } => "bad_checksum",
        RustKlvDecodeError::MissingChecksum => "missing_checksum",
        RustKlvDecodeError::RepeatedTag { .. } => "repeated_tag",
        RustKlvDecodeError::BadTimestamp => "bad_timestamp",
        RustKlvDecodeError::BadKey => "bad_key",
        _ => return unsupported_variant("KlvDecodeError", &err),
    };
    let pyerr = KlvDecodeError::new_err(err.to_string());
    // Same setattr-infallibility rationale as envelope_err above.
    let _ = pyerr.value(py).setattr("variant", variant);
    pyerr
}

/// Convert a marlin-klv `KlvEncodeError` into the Python `KlvEncodeError` with
/// `variant`, `tag` and `kind` attributes.
pub(crate) fn klv_encode_err(py: Python<'_>, err: RustKlvEncodeError) -> PyErr {
    let (variant, tag, kind) = match err {
        RustKlvEncodeError::Unencodable { tag, kind, .. } => {
            ("unencodable", tag, Some(kind.name()))
        }
        RustKlvEncodeError::OutOfRange { tag, .. } => ("out_of_range", tag, None),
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
