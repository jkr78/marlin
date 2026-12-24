"""Each `variant` `Literal` of a stub lists the strings the bindings raise.

A stub types the `variant` of an error class as a `Literal`, and the
strings are written a second time where the bindings convert the Rust
error. Nothing else holds the two lists together: a type checker reads
the stub alone. Each `Literal` is held here to the strings that the
rows of `ROWS` raise. A string the bindings gain needs a row: nothing
derives the rows from the Rust source.
"""

from __future__ import annotations

import ast
import importlib
from collections.abc import Callable
from typing import Union

import pytest

from marlin.ais import (
    AisDecodeOptions,
    AisError,
    AisParser,
    GroupDiscardedError,
    LongPayload,
    PartialDiscardedError,
    ReassemblyError,
)
from marlin.envelope import (
    EnvelopeError,
    EnvelopeGroupError,
    StreamingParser,
    TagBlockGroupAssembler,
    parse,
    parse_line,
)
from marlin.field import FieldState
from marlin.klv import (
    UAS_LS_KEY,
    KlvDecodeError,
    KlvEncodeError,
    KlvError,
    KlvSplitError,
    St0601,
    decode,
    encode,
    packets,
)
from marlin.nmea import Nmea0183DecodeError, decode_hdt

from .ais_vectors import AIVDM_TYPE18_162_BITS, AIVDM_TYPE27_168_BITS, aivdm, tag_block
from .test_envelope_groups import _sentence, _tagged
from .test_klv import TIMESTAMP_ITEM, _packet
from .test_stub_agreement import STUBBED_MODULES, parse_stub

VariantError = Union[
    KlvError, EnvelopeError, EnvelopeGroupError, Nmea0183DecodeError, AisError
]


def _decode_a_wrong_checksum() -> None:
    packet = bytearray(_packet(TIMESTAMP_ITEM))
    packet[-1] ^= 0xFF
    decode(bytes(packet))


def _encode_a_state_the_wire_cannot_carry() -> None:
    s = St0601(timestamp_us=1)
    s.sensor_latitude_deg = FieldState.AtLeast(90.0)
    encode(s)


def _encode_a_value_outside_the_range() -> None:
    s = St0601(timestamp_us=1)
    s.sensor_latitude_deg = 90.0001
    encode(s)


def _feed_a_line_past_the_maximum() -> None:
    p = StreamingParser(max_line_len=64)
    p.feed(b"$" + b"?" * 200)
    next(iter(p.iter(strict=True)))


def _decode_ais(*lines: bytes, options: AisDecodeOptions | None = None) -> None:
    p = AisParser.streaming(options=options)
    for line in lines:
        p.feed(line.rstrip(b"\r\n") + b"\r\n")
    p.next_message()


def _replace_a_tag_block_group() -> None:
    # A second line 1 of a group replaces the open one.
    p = AisParser.streaming()
    line = tag_block(b"g:1-2-7") + aivdm(1, 1, None, "A", b"0", 0)
    p.feed(line.rstrip(b"\r\n") + b"\r\n")
    p.feed(line.rstrip(b"\r\n") + b"\r\n")
    list(p.tagged(strict=True))


# One row for each string: the class raised, its `variant`, and a call
# that raises it. A row names the exact class. `KlvError` has no row: it
# is the base class of the KLV classes, and the bindings raise one of
# those.
ROWS: list[tuple[type[VariantError], str, Callable[[], object]]] = [
    # `decode`: the input ends before the 16 bytes of the key.
    (KlvDecodeError, "truncated", lambda: decode(UAS_LS_KEY[:10])),
    # The outer length is the indefinite form.
    (KlvDecodeError, "length_overflow", lambda: decode(UAS_LS_KEY + b"\x80")),
    (KlvDecodeError, "trailing_bytes", lambda: decode(_packet(TIMESTAMP_ITEM) + b"\xaa")),
    # Tag 5 claims 2 bytes and 1 lies inside the packet.
    (
        KlvDecodeError,
        "item_overrun",
        lambda: decode(_packet(TIMESTAMP_ITEM + bytes([5, 2, 0x71]), checksum=False)),
    ),
    # 80 05 spells Tag 5 with a leading 0x80 byte.
    (KlvDecodeError, "bad_tag", lambda: decode(_packet(TIMESTAMP_ITEM + bytes([0x80, 5, 0])))),
    (KlvDecodeError, "bad_checksum", _decode_a_wrong_checksum),
    (KlvDecodeError, "missing_checksum", lambda: decode(_packet(TIMESTAMP_ITEM, checksum=False))),
    (KlvDecodeError, "repeated_tag", lambda: decode(_packet(TIMESTAMP_ITEM + TIMESTAMP_ITEM))),
    # Tag 65 alone: no Tag 2.
    (KlvDecodeError, "bad_timestamp", lambda: decode(_packet(bytes([65, 1, 9])))),
    (KlvDecodeError, "bad_key", lambda: decode(b"\x00" * 20)),
    # `encode`.
    (KlvEncodeError, "unencodable", _encode_a_state_the_wire_cannot_carry),
    (KlvEncodeError, "out_of_range", _encode_a_value_outside_the_range),
    # Strict iteration over `packets`.
    (KlvSplitError, "not_a_key", lambda: next(packets(b"\xff\xff\xff", strict=True))),
    (
        KlvSplitError,
        "truncated",
        lambda: next(packets(_packet(TIMESTAMP_ITEM)[:20], strict=True)),
    ),
    (
        KlvSplitError,
        "length_overflow",
        lambda: next(packets(UAS_LS_KEY + b"\x80", strict=True)),
    ),
    # `marlin.envelope.parse`.
    (EnvelopeError, "missing_start_delimiter", lambda: parse(b"garbage")),
    (EnvelopeError, "missing_checksum_delimiter", lambda: parse(b"$GPGGA,foo")),
    (EnvelopeError, "invalid_checksum_digits", lambda: parse(b"$GPGGA,foo*ZZ")),
    (EnvelopeError, "checksum_mismatch", lambda: parse(b"$GPGGA,nothing*FF")),
    (
        EnvelopeError,
        "invalid_utf8_in_sentence_type",
        lambda: parse(_sentence(b"GP\xff\xff\xff,1")),
    ),
    (EnvelopeError, "talker_too_short", lambda: parse(_sentence(b"X,f"))),
    (EnvelopeError, "malformed_tag_block", lambda: parse(b"\\no_close_backslash")),
    (EnvelopeError, "line_too_long", _feed_a_line_past_the_maximum),
    # A `g:` field with two numbers where it takes three.
    (
        EnvelopeGroupError,
        "invalid_grouping",
        lambda: parse(_tagged(b"g:1-2", b"GPGGA,1")).tag_blocks.grouping(),
    ),
    # Line 2 of a TAG block group that no first line opened.
    (
        EnvelopeGroupError,
        "line_out_of_order",
        lambda: TagBlockGroupAssembler().feed(parse_line(_tagged(b"g:2-2-7", b"GPGGA,2"))),
    ),
    (
        EnvelopeGroupError,
        "too_many_lines",
        lambda: TagBlockGroupAssembler(max_lines=2).feed(
            parse_line(_tagged(b"g:1-3-7", b"GPGGA,1"))
        ),
    ),
    # A sentence decoder of `marlin.nmea`: an HDT sentence with no field.
    (Nmea0183DecodeError, "not_enough_fields", lambda: decode_hdt(parse(_sentence(b"GPHDT")))),
    # A GGA sentence with the two fields an HDT needs.
    (
        Nmea0183DecodeError,
        "wrong_sentence_type",
        lambda: decode_hdt(parse(_sentence(b"GPGGA,123519,4807.038"))),
    ),
    # `AisParser`.
    (AisError, "envelope", lambda: _decode_ais(b"!AIVDM,nothing*FF")),
    (AisError, "not_an_ais_sentence", lambda: _decode_ais(_sentence(b"GPGGA,1"))),
    (AisError, "malformed_wrapper", lambda: _decode_ais(aivdm(0, 0, None, "A", b"0", 0))),
    (AisError, "invalid_armor_char", lambda: _decode_ais(aivdm(1, 1, None, "A", b"~~~", 0))),
    (AisError, "invalid_fill_bits", lambda: _decode_ais(aivdm(1, 1, None, "A", b"0", 6))),
    (AisError, "payload_too_short", lambda: _decode_ais(aivdm(1, 1, None, "A", b"0", 1))),
    (AisError, "payload_below_floor", lambda: _decode_ais(AIVDM_TYPE18_162_BITS)),
    (
        AisError,
        "payload_above_ceiling",
        lambda: _decode_ais(
            AIVDM_TYPE27_168_BITS,
            options=AisDecodeOptions(long_payload=LongPayload.REJECT),
        ),
    ),
    (
        ReassemblyError,
        "reassembly_out_of_order",
        lambda: _decode_ais(aivdm(2, 2, 1, "A", b"0", 0)),
    ),
    (
        PartialDiscardedError,
        "reassembly_discarded",
        lambda: _decode_ais(
            aivdm(2, 1, 3, "A", b"0", 0),
            aivdm(2, 1, 3, "A", b"0", 0),
        ),
    ),
    (GroupDiscardedError, "group_discarded", _replace_a_tag_block_group),
]


def stub_variant_literals() -> dict[type, set[str]]:
    """Map each class whose stub declares a `variant` attribute to its strings.

    Fails for a `variant` that is typed as anything but a `Literal`.
    """
    literals: dict[type, set[str]] = {}
    for module_name in STUBBED_MODULES:
        module = importlib.import_module(module_name)
        for node in parse_stub(module_name).body:
            if not isinstance(node, ast.ClassDef):
                continue
            for item in node.body:
                if not (
                    isinstance(item, ast.AnnAssign)
                    and isinstance(item.target, ast.Name)
                    and item.target.id == "variant"
                ):
                    continue
                annotation = item.annotation
                assert (
                    isinstance(annotation, ast.Subscript)
                    and isinstance(annotation.value, ast.Name)
                    and annotation.value.id == "Literal"
                ), f"{module_name}.{node.name}.variant is not a Literal"
                members = annotation.slice
                elements = members.elts if isinstance(members, ast.Tuple) else [members]
                literals[getattr(module, node.name)] = {ast.literal_eval(e) for e in elements}
    return literals


def test_the_stubs_declare_a_variant_on_the_row_classes_and_on_klv_error() -> None:
    # Guards the Literal test below against passing on no classes at all,
    # and against a row whose class has no `variant` in its stub.
    raised = {error_class for error_class, _, _ in ROWS}

    assert stub_variant_literals().keys() == raised | {KlvError}
    # The base class is in the stub for a handler that catches every KLV
    # error. A row for it would say the bindings raise it bare.
    assert KlvError not in raised


@pytest.mark.parametrize(
    ("error_class", "variant", "raise_it"),
    ROWS,
    ids=[f"{error_class.__name__}-{variant}" for error_class, variant, _ in ROWS],
)
def test_a_row_raises_its_class_with_its_variant(
    error_class: type[VariantError], variant: str, raise_it: Callable[[], object]
) -> None:
    with pytest.raises(error_class) as raised:
        raise_it()

    assert type(raised.value) is error_class
    assert raised.value.variant == variant


def test_a_variant_literal_lists_the_strings_its_rows_raise() -> None:
    # A row of a subclass is a row of its base: a `KlvEncodeError` is a
    # `KlvError`, so the base lists the strings of its subclasses.
    for stub_class, literal in stub_variant_literals().items():
        raised = {
            variant for error_class, variant, _ in ROWS if issubclass(error_class, stub_class)
        }

        assert raised == literal, stub_class.__name__
