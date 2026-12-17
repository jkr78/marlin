"""Unit tests for marlin.klv (MISB ST 0601 KLV)."""

from __future__ import annotations

import math

import pytest

from marlin.field import FieldState
from marlin.klv import (
    UAS_LS_KEY,
    KlvDecodeError,
    KlvEncodeError,
    KlvError,
    KlvSplitError,
    Packet,
    St0601,
    TagInfo,
    decode,
    encode,
    packets,
    precision_timestamp_us,
    tag_name,
    tag_number,
    tags,
)

TIMESTAMP_ITEM = bytes([0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 7])  # Tag 2, ts=7


def _bcc(data: bytes) -> int:
    # ST 0601 Tag 1: 16-bit running sum, even index -> high byte, odd -> low.
    total = 0
    for i, b in enumerate(data):
        total = (total + (b << (8 * ((i + 1) % 2)))) & 0xFFFF
    return total


def _packet(items: bytes, *, checksum: bool = True, after_checksum: bytes = b"") -> bytes:
    # Frame raw items with the UAS LS key, a short-form outer length and a
    # correct Tag 1 checksum, so a test can place any tag with any length.
    # `after_checksum` holds items placed after that Tag 1, inside the set.
    body_len = len(items) + (4 if checksum else 0) + len(after_checksum)
    head = UAS_LS_KEY + bytes([body_len]) + items
    if not checksum:
        return head
    head += bytes([0x01, 0x02])
    return head + _bcc(head).to_bytes(2, "big") + after_checksum


def test_round_trip_engineering_values() -> None:
    s = St0601(timestamp_us=1_700_000_000_000_000)
    s.sensor_latitude_deg = FieldState.Value(60.1768)
    s.platform_heading_deg = 159.97  # a bare number becomes Value
    got = decode(encode(s))
    assert isinstance(got.sensor_latitude_deg, FieldState.Value)
    assert got.sensor_latitude_deg.value == pytest.approx(60.1768, abs=1e-6)
    assert got.platform_heading_deg.value == pytest.approx(159.97, abs=1e-2)
    assert got.timestamp_us == 1_700_000_000_000_000


def test_timestamp_us_is_required() -> None:
    with pytest.raises(TypeError, match="timestamp_us"):
        St0601()  # type: ignore[call-arg]


def test_version_is_a_field_state() -> None:
    assert St0601(timestamp_us=1).version == FieldState.NotAvailable()
    assert St0601(timestamp_us=1, version=11).version == FieldState.Value(11)
    s = St0601(timestamp_us=1)
    s.version = FieldState.Value(3)
    assert decode(encode(s)).version == FieldState.Value(3)
    s.version = None
    assert s.version == FieldState.NotAvailable()


def test_setter_coerces_none_and_bare_values() -> None:
    s = St0601(timestamp_us=1)
    s.platform_roll_deg = -12.5
    assert s.platform_roll_deg == FieldState.Value(-12.5)
    s.platform_roll_deg = None
    assert s.platform_roll_deg == FieldState.NotAvailable()
    s.platform_roll_deg = FieldState.SenderError(-32768)
    assert s.platform_roll_deg == FieldState.SenderError(-32768)


def test_setter_rejects_a_non_number() -> None:
    s = St0601(timestamp_us=1)
    with pytest.raises(TypeError, match="must be real number, not str"):
        s.platform_roll_deg = "12.5"  # type: ignore[assignment]


def test_raw_properties_are_gone() -> None:
    s = St0601(timestamp_us=1)
    assert not hasattr(s, "raw_platform_heading")
    assert not hasattr(s, "raw_sensor_latitude")


def test_omitted_tag_is_not_available() -> None:
    got = decode(_packet(TIMESTAMP_ITEM))
    assert got.sensor_latitude_deg == FieldState.NotAvailable()
    assert got.version == FieldState.NotAvailable()
    assert got.unknown == []


def test_signed_error_indicator_is_a_sender_error() -> None:
    # Tag 13 = i32::MIN on the wire.
    got = decode(_packet(TIMESTAMP_ITEM + bytes([13, 4, 0x80, 0, 0, 0])))
    assert got.sensor_latitude_deg == FieldState.SenderError(-2_147_483_648)
    assert got.sensor_latitude_deg.value is None


def test_sender_error_round_trips_through_encode() -> None:
    s = St0601(timestamp_us=1)
    s.sensor_latitude_deg = FieldState.SenderError(-2_147_483_648)
    assert decode(encode(s)).sensor_latitude_deg == FieldState.SenderError(
        -2_147_483_648
    )


def test_wrong_length_tag_is_invalid_and_keeps_its_bytes() -> None:
    # Tag 13 is a 4-byte tag; 3 bytes cannot be read.
    packet = _packet(TIMESTAMP_ITEM + bytes([13, 3, 0x01, 0x02, 0x03]))
    got = decode(packet)
    assert got.sensor_latitude_deg == FieldState.Invalid(None)
    assert got.unknown == [(13, b"\x01\x02\x03")]
    assert encode(got) == packet


def test_tag_occurring_twice_is_invalid_and_keeps_every_occurrence() -> None:
    # Two readable Tag 13 items: ST 0601 allows one, so neither is picked.
    first = bytes([13, 4, 0x40, 0x00, 0x00, 0x00])
    second = bytes([13, 4, 0x20, 0x00, 0x00, 0x00])
    packet = _packet(TIMESTAMP_ITEM + first + second)
    got = decode(packet)
    assert got.sensor_latitude_deg == FieldState.Invalid(None)
    assert got.unknown == [
        (13, b"\x40\x00\x00\x00"),
        (13, b"\x20\x00\x00\x00"),
    ]
    assert encode(got) == packet


def test_missing_timestamp_raises_bad_timestamp() -> None:
    with pytest.raises(KlvDecodeError, match="Tag 2 precision timestamp absent") as ei:
        decode(_packet(bytes([65, 1, 9])))
    assert ei.value.variant == "bad_timestamp"


def test_missing_checksum_raises_missing_checksum() -> None:
    with pytest.raises(KlvDecodeError, match="Tag 1 checksum absent") as ei:
        decode(_packet(TIMESTAMP_ITEM, checksum=False))
    assert ei.value.variant == "missing_checksum"


def test_item_after_the_checksum_raises_missing_checksum() -> None:
    heading = bytes([5, 2, 0x71, 0xC2])
    with pytest.raises(KlvDecodeError, match="not the final item") as ei:
        decode(_packet(TIMESTAMP_ITEM, after_checksum=heading))
    assert ei.value.variant == "missing_checksum"


def test_two_timestamps_raise_repeated_tag() -> None:
    second = bytes([0x02, 0x08, 0, 0, 0, 0, 0, 0, 0, 8])  # Tag 2, ts=8
    packet = _packet(TIMESTAMP_ITEM + second)
    with pytest.raises(KlvDecodeError, match="Tag 2 occurs more than once") as ei:
        decode(packet)
    assert ei.value.variant == "repeated_tag"
    assert not hasattr(ei.value, "tag")
    # The peek returns the first Tag 2 and reads nothing after it.
    assert precision_timestamp_us(packet) == 7


def test_bytes_after_the_packet_raise_trailing_bytes() -> None:
    packet = _packet(TIMESTAMP_ITEM)
    with pytest.raises(KlvDecodeError, match="2 bytes after the packet's declared end") as ei:
        decode(packet + b"\xaa\xbb")
    assert ei.value.variant == "trailing_bytes"
    assert not hasattr(ei.value, "offset")
    # The peek takes exactly one packet too.
    with pytest.raises(KlvDecodeError) as peek:
        precision_timestamp_us(packet + b"\xaa\xbb")
    assert peek.value.variant == "trailing_bytes"


def test_two_packets_in_one_buffer_raise_trailing_bytes() -> None:
    first = encode(St0601(timestamp_us=7))
    second = encode(St0601(timestamp_us=8))
    with pytest.raises(KlvDecodeError) as ei:
        decode(first + second)
    assert ei.value.variant == "trailing_bytes"
    assert decode(first).timestamp_us == 7
    assert decode(second).timestamp_us == 8


def test_item_past_the_declared_end_raises_item_overrun() -> None:
    # Tag 5 claims 2 bytes and 1 lies inside the packet.
    packet = _packet(TIMESTAMP_ITEM + bytes([5, 2, 0x71]), checksum=False)
    with pytest.raises(KlvDecodeError, match="Tag 5 item at offset 27 runs past") as ei:
        decode(packet)
    assert ei.value.variant == "item_overrun"
    assert not hasattr(ei.value, "tag")
    # The peek stops at the first Tag 2 and never reaches the item.
    assert precision_timestamp_us(packet) == 7


def test_bad_key_raises() -> None:
    with pytest.raises(KlvDecodeError, match="key is not the UAS Datalink Local Set key") as ei:
        decode(b"\x00" * 20)
    assert ei.value.variant == "bad_key"


def test_corrupted_checksum_raises_bad_checksum() -> None:
    packet = bytearray(_packet(TIMESTAMP_ITEM))
    packet[-1] ^= 0xFF
    with pytest.raises(KlvDecodeError, match="checksum mismatch") as ei:
        decode(bytes(packet))
    assert ei.value.variant == "bad_checksum"


def test_klv_decode_error_is_a_klv_error() -> None:
    assert issubclass(KlvDecodeError, KlvError)


def test_klv_encode_error_is_a_klv_error() -> None:
    assert issubclass(KlvEncodeError, KlvError)


def test_over_range_bound_is_unencodable() -> None:
    s = St0601(timestamp_us=1)
    s.sensor_latitude_deg = FieldState.AtLeast(90.0)
    with pytest.raises(KlvEncodeError, match="tag 13 cannot carry the at_least state") as ei:
        encode(s)
    assert ei.value.variant == "unencodable"
    assert ei.value.tag == 13
    assert ei.value.kind == "at_least"


def test_foreign_sender_error_code_is_unencodable() -> None:
    s = St0601(timestamp_us=1)
    s.platform_heading_deg = FieldState.SenderError(-1)
    with pytest.raises(KlvEncodeError, match="tag 5 cannot carry the sender_error state") as ei:
        encode(s)
    assert ei.value.variant == "unencodable"
    assert ei.value.tag == 5
    assert ei.value.kind == "sender_error"


@pytest.mark.parametrize("bad", [90.0001, -90.0001, math.nan])
def test_value_outside_range_or_nan_is_out_of_range(bad: float) -> None:
    s = St0601(timestamp_us=1)
    s.sensor_latitude_deg = bad
    with pytest.raises(KlvEncodeError, match="tag 13 value is outside") as ei:
        encode(s)
    assert ei.value.variant == "out_of_range"
    assert ei.value.tag == 13
    assert ei.value.kind is None


def test_range_ends_encode() -> None:
    s = St0601(timestamp_us=1)
    s.sensor_latitude_deg = 90.0
    s.platform_heading_deg = 360.0
    got = decode(encode(s))
    assert got.sensor_latitude_deg == FieldState.Value(90.0)
    assert got.platform_heading_deg == FieldState.Value(360.0)


def test_precision_timestamp_us_peek() -> None:
    s = St0601(timestamp_us=0x0102_0304_0506_0708)
    assert precision_timestamp_us(encode(s)) == 0x0102_0304_0506_0708


def test_known_tag_does_not_leak_into_unknown() -> None:
    # A typed tag with the right length decodes into its field, never into `unknown`.
    got = decode(_packet(TIMESTAMP_ITEM + bytes([5, 2, 0x71, 0xC2])))
    # 0x71c2 = 29122 -> 159.97436484321355 deg (klvdata KAT).
    assert got.platform_heading_deg.value == pytest.approx(159.97436484321355, abs=1e-9)
    assert got.unknown == []


def test_tag_cut_off_by_the_declared_end_raises_item_overrun_with_no_tag() -> None:
    # 81 is the first byte of a tag of 128 or above and the last of the packet.
    packet = _packet(TIMESTAMP_ITEM + bytes([0x81]), checksum=False)
    with pytest.raises(KlvDecodeError, match="^item at offset 27 runs past") as ei:
        decode(packet)
    assert ei.value.variant == "item_overrun"


def test_tag_with_a_leading_0x80_byte_raises_bad_tag() -> None:
    # 80 02 spells Tag 2 with a leading 0x80 byte: it is no timestamp.
    packet = _packet(bytes([0x80, 2, 8]) + (7).to_bytes(8, "big"))
    with pytest.raises(KlvDecodeError, match="tag at offset 17") as ei:
        decode(packet)
    assert ei.value.variant == "bad_tag"
    with pytest.raises(KlvDecodeError) as ei:
        precision_timestamp_us(packet)
    assert ei.value.variant == "bad_tag"


def test_tag_above_the_largest_raises_bad_tag() -> None:
    # 8F FF FF FF 7F is 2**32 - 1, the largest tag; 90 80 80 80 00 is one above.
    largest = _packet(TIMESTAMP_ITEM + bytes([0x8F, 0xFF, 0xFF, 0xFF, 0x7F, 1, 0xAA]))
    assert decode(largest).unknown == [(2**32 - 1, b"\xaa")]
    above = _packet(TIMESTAMP_ITEM + bytes([0x90, 0x80, 0x80, 0x80, 0x00, 1, 0xAA]))
    with pytest.raises(KlvDecodeError) as ei:
        decode(above)
    assert ei.value.variant == "bad_tag"


def test_tag_of_128_or_above_round_trips() -> None:
    # The examples of ST 0601.19 for Item 130 (Airbase Locations), 81 02 on
    # the wire with a value of 24 bytes, and Item 136 (Leap Seconds) of 30 s.
    airbases = bytes.fromhex("0B406BC20919BDA554070E000B40783CB819A2927407C600")
    packet = _packet(
        TIMESTAMP_ITEM + bytes([0x81, 0x02, 0x18]) + airbases + bytes([0x81, 0x08, 0x01, 0x1E])
    )
    got = decode(packet)
    assert got.timestamp_us == 7
    assert got.unknown == [(130, airbases), (136, b"\x1e")]
    assert encode(got) == packet
    assert precision_timestamp_us(packet) == 7


def test_unknown_tag_round_trips() -> None:
    # Golden packet: ts=7 plus unknown tags 0x70=[DE AD] and 0x71=[01],
    # with a correct BCC-16 (0x1D14). A tag this crate does not type surfaces
    # in `unknown` and re-encodes verbatim. (Python cannot construct unknown
    # tags — the `unknown` getter is read-only — so this drives a golden.)
    packet = bytes(
        [
            0x06, 0x0E, 0x2B, 0x34, 0x02, 0x0B, 0x01, 0x01,
            0x0E, 0x01, 0x03, 0x01, 0x01, 0x00, 0x00, 0x00,
            0x15,  # outer BER length
            0x02, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07,  # Tag 2, ts=7
            0x70, 0x02, 0xDE, 0xAD,  # unknown tag 0x70
            0x71, 0x01, 0x01,  # unknown tag 0x71
            0x01, 0x02, 0x1D, 0x14,  # Tag 1 checksum
        ]
    )
    got = decode(packet)
    assert got.timestamp_us == 7
    assert got.unknown == [(0x70, b"\xde\xad"), (0x71, b"\x01")]
    assert encode(got) == packet  # unknown tags preserved byte-exact


def test_repr_starts_with_the_timestamp_and_the_version_and_ends_with_unknown() -> None:
    text = repr(St0601(timestamp_us=7, version=11))

    assert text.startswith(
        "St0601(timestamp_us=7, version=FieldState.Value(11), platform_heading_deg="
    )
    assert text.endswith(", unknown=[])")


def test_uas_ls_key_frames_encoded_output() -> None:
    # The exported key is the exact 16-byte prefix of every encoded packet.
    assert isinstance(UAS_LS_KEY, bytes)
    assert len(UAS_LS_KEY) == 16
    wire = encode(St0601(timestamp_us=1))
    assert wire[:16] == UAS_LS_KEY


def test_tag_registry_covers_all_decodable_tags() -> None:
    registry = tags()
    numbers = [t.number for t in registry]
    assert len(registry) == 22  # 20 scaled + Tag 2 + Tag 65
    assert numbers == sorted(numbers), "ascending tag order"
    assert numbers[0] == 2 and numbers[-1] == 65
    assert 1 not in numbers, "Tag 1 checksum is framing, not a field"


def test_tag_info_fields_and_units() -> None:
    by_number = {t.number: t for t in tags()}
    lat = by_number[13]
    assert isinstance(lat, TagInfo)
    assert lat.name == "sensor_latitude"
    assert lat.unit == "deg"
    assert by_number[2].name == "timestamp"
    assert by_number[2].unit == "us"
    assert by_number[65].name == "version"
    assert by_number[65].unit is None


def test_tag_name_and_number_are_inverse() -> None:
    for t in tags():
        assert tag_number(t.name) == t.number
        assert tag_name(t.number) == t.name


def test_tag_lookups_return_none_for_unknown() -> None:
    assert tag_number("not_a_tag") is None
    assert tag_number("sensor_latitude_deg") is None  # field, not base name
    assert tag_name(1) is None  # checksum tag
    assert tag_name(200) is None
    assert tag_name(300) is None
    assert tag_name(2**32 - 1) is None


def test_tag_name_of_a_number_no_tag_can_be_raises_overflow_error() -> None:
    with pytest.raises(OverflowError, match="number too large to fit in target type"):
        tag_name(2**32)
    with pytest.raises(OverflowError, match="number too small to fit in target type"):
        tag_name(-1)


def test_every_scaled_tag_has_a_property_named_from_the_registry() -> None:
    # The binding lists the twenty properties by hand; the codec's own registry
    # names the tags, so the two must agree. Tag 2 and Tag 65 are the framing fields.
    scaled = [t for t in tags() if t.number not in (2, 65)]
    assert len(scaled) == 20
    s = St0601(timestamp_us=1)
    for t in scaled:
        assert t.unit is not None
        prop = f"{t.name}_{t.unit}"
        assert getattr(s, prop) == FieldState.NotAvailable(), prop
        setattr(s, prop, 1.0)
        assert getattr(s, prop) == FieldState.Value(1.0), prop


def test_the_timestamp_tag_names_its_property_the_same_way() -> None:
    timestamp = next(t for t in tags() if t.number == 2)
    assert getattr(St0601(timestamp_us=7), f"{timestamp.name}_{timestamp.unit}") == 7


def test_tag_info_is_hashable() -> None:
    # Frozen + hashable so census code can dedupe into a set.
    assert len(set(tags())) == len(tags())


# MISB ST 0903 VMTI Local Set: a key `decode` does not take.
VMTI_LS_KEY = bytes.fromhex("060e2b34020b01010e01030306000000")


def test_packets_yields_each_packet_of_a_buffer() -> None:
    first = encode(St0601(timestamp_us=1))
    second = encode(St0601(timestamp_us=2))

    found = list(packets(first + second))

    assert [p.bytes for p in found] == [first, second]
    assert [p.offset for p in found] == [0, len(first)]
    assert [decode(p.bytes).timestamp_us for p in found] == [1, 2]


def test_packets_of_an_empty_buffer_yields_nothing() -> None:
    assert list(packets(b"")) == []


def test_a_packet_gives_its_key_value_bytes_and_offset() -> None:
    wire = _packet(TIMESTAMP_ITEM)

    (packet,) = packets(wire)

    assert isinstance(packet, Packet)
    assert packet.key == UAS_LS_KEY
    # 16 bytes of key and one octet of outer length come before the value.
    assert packet.value == wire[17:]
    assert packet.bytes == wire
    assert packet.offset == 0


def test_a_packet_after_other_bytes_gives_its_own_value_and_offset() -> None:
    # 300 bytes of value take the long form of the outer length: 0x82 and
    # two octets, so the value starts 19 bytes into the packet.
    long_form = VMTI_LS_KEY + bytes([0x82, 0x01, 0x2C]) + b"\x5a" * 300
    empty = VMTI_LS_KEY + bytes([0x00])

    first, second = packets(b"\xff\xff" + long_form + empty)

    assert first.offset == 2
    assert first.bytes == long_form
    assert first.value == b"\x5a" * 300
    assert second.offset == 2 + len(long_form)
    assert second.bytes == empty
    assert second.value == b""


def test_packets_yields_a_packet_of_another_key() -> None:
    vmti = VMTI_LS_KEY + bytes([4, 0x01, 0x02, 0xAB, 0xCD])
    uas = _packet(TIMESTAMP_ITEM)

    found = list(packets(vmti + uas))

    assert [p.key for p in found] == [VMTI_LS_KEY, UAS_LS_KEY]
    assert found[0].value == bytes([0x01, 0x02, 0xAB, 0xCD])
    assert found[0].bytes == vmti


def test_a_packet_that_fails_decode_does_not_lose_the_one_after_it() -> None:
    refused = bytearray(_packet(TIMESTAMP_ITEM))
    refused[-1] ^= 0xFF
    taken = encode(St0601(timestamp_us=2))

    first, second = packets(bytes(refused) + taken)

    with pytest.raises(KlvDecodeError, match="checksum mismatch") as ei:
        decode(first.bytes)
    assert ei.value.variant == "bad_checksum"
    assert decode(second.bytes).timestamp_us == 2


def test_lenient_iteration_skips_bytes_that_are_not_a_packet() -> None:
    first = encode(St0601(timestamp_us=1))
    second = encode(St0601(timestamp_us=2))

    found = list(packets(b"\xff\xff\xff" + first + b"\x00" * 5 + second))

    assert [p.offset for p in found] == [3, 3 + len(first) + 5]
    assert [p.bytes for p in found] == [first, second]


def test_lenient_iteration_skips_a_packet_cut_short_at_the_end() -> None:
    whole = encode(St0601(timestamp_us=1))
    cut = encode(St0601(timestamp_us=2))[:20]

    assert [p.bytes for p in packets(whole + cut)] == [whole]


def test_strict_iteration_raises_not_a_key_for_bytes_before_a_packet() -> None:
    wire = b"\xff\xff\xff" + _packet(TIMESTAMP_ITEM)

    with pytest.raises(KlvSplitError, match="3 bytes at offset 0 do not begin with a key") as ei:
        next(packets(wire, strict=True))

    assert ei.value.variant == "not_a_key"
    assert ei.value.offset == 0
    assert ei.value.count == 3


def test_strict_iteration_raises_truncated_at_the_offset_to_carry_over() -> None:
    whole = _packet(TIMESTAMP_ITEM)
    cut = _packet(TIMESTAMP_ITEM)[:20]
    walk = packets(whole + cut, strict=True)
    assert next(walk).bytes == whole

    with pytest.raises(KlvSplitError, match="runs past the end of the buffer") as ei:
        next(walk)

    assert ei.value.variant == "truncated"
    assert ei.value.offset == len(whole)
    assert ei.value.count == 20
    assert (whole + cut)[ei.value.offset :] == cut


def test_strict_iteration_raises_length_overflow_for_an_indefinite_outer_length() -> None:
    wire = UAS_LS_KEY + bytes([0x80, 0x01, 0x02])

    with pytest.raises(KlvSplitError, match="outer length of the packet at offset 0") as ei:
        next(packets(wire, strict=True))

    assert ei.value.variant == "length_overflow"
    assert ei.value.offset == 0
    assert ei.value.count == len(wire)


def test_strict_iteration_resumes_after_the_bytes_it_raised_for() -> None:
    first = encode(St0601(timestamp_us=1))
    second = encode(St0601(timestamp_us=2))
    walk = packets(first + b"\x00" * 5 + second, strict=True)

    assert next(walk).bytes == first
    with pytest.raises(KlvSplitError) as ei:
        next(walk)
    assert ei.value.variant == "not_a_key"
    assert (ei.value.offset, ei.value.count) == (len(first), 5)
    assert next(walk).bytes == second
    with pytest.raises(StopIteration):
        next(walk)


def test_klv_split_error_is_a_klv_error() -> None:
    assert issubclass(KlvSplitError, KlvError)


def test_packets_takes_strict_by_keyword_only() -> None:
    with pytest.raises(TypeError, match="takes 1 positional argument"):
        packets(b"", True)  # type: ignore[call-arg]


def test_packets_takes_bytes_only() -> None:
    with pytest.raises(TypeError, match="bytearray"):
        packets(bytearray(b""))  # type: ignore[arg-type]


@pytest.mark.parametrize("name", ["key", "value", "bytes", "offset"])
def test_a_packet_is_read_only(name: str) -> None:
    (packet,) = packets(_packet(TIMESTAMP_ITEM))

    with pytest.raises(
        AttributeError,
        match=f"attribute '{name}' of 'marlin.klv.Packet' objects is not writable",
    ):
        setattr(packet, name, None)


def test_packets_at_the_same_offset_with_the_same_bytes_are_equal_and_hash_alike() -> None:
    wire = _packet(TIMESTAMP_ITEM)

    (one,) = packets(wire)
    (other,) = packets(wire)
    (moved,) = packets(b"\xff" + wire)

    assert one == other
    assert hash(one) == hash(other)
    assert one != moved


def test_packet_repr_names_the_offset_the_key_and_the_length() -> None:
    wire = _packet(TIMESTAMP_ITEM)

    (packet,) = packets(wire)

    assert repr(packet) == f"Packet(offset=0, key {UAS_LS_KEY.hex()}, {len(wire)} bytes)"
