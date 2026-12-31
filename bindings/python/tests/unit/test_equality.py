"""A binding class compares and hashes by what it holds.

That holds for every public binding class unless it is listed here as one
that keeps identity, so a new class is held to it the day it is exported.
"""

from __future__ import annotations

import ast
import importlib
from collections.abc import Callable

import pytest

import marlin.ais as ais
import marlin.klv as klv
import marlin.nmea as nmea
from marlin.ais import AisParser
from marlin.dataclasses import to_dataclass
from marlin.nmea import Nmea0183Parser, PrdidDialect

from .ais_vectors import AIVDM_TYPE1, aivdm, tag_block
from .test_stub_agreement import STUBBED_MODULES, parse_stub

# The classes of which two objects are never equal, however alike, and why.
IDENTITY = {
    "OneShotParser": "a parser: it holds a buffer and its place in it",
    "StreamingParser": "a parser: it holds a buffer and its place in it",
    "Nmea0183Parser": "a parser: it holds a sentence source",
    "AisParser": "a parser: it holds a sentence source and open messages",
    "TagBlockGroupAssembler": "a tool: it holds the open groups",
    "BitReader": "a tool: it holds a cursor over a payload",
}

# The classes with setters, and why each has no hash.
MUTABLE = {
    "St0601": "a local set is built by assignment; one changed inside a `set` would be lost",
}


def public_classes() -> dict[str, type]:
    """Every public binding class by name, exceptions left out."""
    classes = {}
    for module_name in STUBBED_MODULES:
        module = importlib.import_module(module_name)
        for name in module.__all__:
            obj = getattr(module, name)
            if isinstance(obj, type) and not issubclass(obj, Exception):
                classes[name] = obj
    return classes


def value_classes() -> dict[str, type]:
    """The public binding classes that compare by what they hold."""
    return {name: cls for name, cls in public_classes().items() if name not in IDENTITY}


def stub_members(binding_class: type) -> dict[str, ast.stmt]:
    """What a class declares in its stub, by name."""
    for node in parse_stub(binding_class.__module__).body:
        if isinstance(node, ast.ClassDef) and node.name == binding_class.__name__:
            members: dict[str, ast.stmt] = {}
            for item in node.body:
                if isinstance(item, ast.FunctionDef):
                    members[item.name] = item
                elif isinstance(item, ast.AnnAssign) and isinstance(item.target, ast.Name):
                    members[item.target.id] = item
            return members
    raise AssertionError(f"no stub has the class {binding_class.__name__}")


# ---------- the rule, over every public class ----------


def test_the_identity_and_mutable_lists_name_public_classes() -> None:
    classes = public_classes()

    assert set(IDENTITY) <= set(classes)
    assert set(MUTABLE) <= set(classes)
    assert not set(IDENTITY) & set(MUTABLE)


@pytest.mark.parametrize("name", sorted(public_classes()))
def test_a_class_defines_equality_unless_it_keeps_identity(name: str) -> None:
    binding_class = public_classes()[name]

    assert ("__eq__" in vars(binding_class)) == (name not in IDENTITY)


@pytest.mark.parametrize("name", sorted(value_classes()))
def test_a_class_that_compares_has_a_hash_of_its_own_unless_it_is_mutable(name: str) -> None:
    binding_class = value_classes()[name]

    assert "__hash__" in vars(binding_class)
    assert (binding_class.__hash__ is None) == (name in MUTABLE)


@pytest.mark.parametrize("name", sorted(public_classes()))
def test_the_stub_declares_what_the_class_does(name: str) -> None:
    members = stub_members(public_classes()[name])

    if name in IDENTITY:
        assert "__eq__" not in members
        assert "__hash__" not in members
    elif name in MUTABLE:
        assert isinstance(members["__eq__"], ast.FunctionDef)
        declared = members["__hash__"]
        assert isinstance(declared, ast.AnnAssign)
        assert ast.unparse(declared.annotation) == "ClassVar[None]"
    else:
        assert isinstance(members["__eq__"], ast.FunctionDef)
        assert isinstance(members["__hash__"], ast.FunctionDef)


# ---------- a row per class ----------


def _decode(sentence: bytes) -> object:
    p = Nmea0183Parser.streaming()
    p.feed(sentence + b"\r\n")
    return p.next_message()


def _frame(body: bytes) -> bytes:
    checksum = 0
    for byte in body:
        checksum ^= byte
    return b"$" + body + b"*%02X" % checksum


def _tagged(run: bytes) -> object:
    p = AisParser.streaming()
    p.feed(run + AIVDM_TYPE1)
    return p.next_tagged_message()


def _discarded_partial(seq_id: int) -> object:
    # A new first fragment on the channel and sequential id of a partial
    # replaces it; the discard record is on the error.
    parser = AisParser.streaming()
    parser.feed(aivdm(2, 1, seq_id, "A", b"XXXXXXX", 0))
    parser.feed(aivdm(2, 1, seq_id, "A", b"XXXXXXX", 0))
    with pytest.raises(
        ais.PartialDiscardedError, match=r"replaced, fragments held: 1"
    ) as raised:
        parser.next_message()
    return raised.value.partial


def _local_set(latitude_deg: float) -> klv.St0601:
    local_set = klv.St0601(timestamp_us=1_700_000_000_000_000)
    local_set.sensor_latitude_deg = latitude_deg
    return local_set


TTM = b"RATTM,12,1.23,45.6,T,7.8,90.1,R,2.5,-11.0,S,TGT1,T,R,123519.00,R"
TLL = b"RATLL,7,4807.038,N,01131.000,E,TGT7,123519,T,R"

# For each class: how to build an object, and how to build one that
# differs from it in one property. Each is called afresh, so the equal pair
# is two objects.
ROWS: dict[str, tuple[Callable[[], object], Callable[[], object]]] = {
    "Gga": (
        lambda: nmea.Gga(talker=b"GP", latitude_deg=60.5, hdop=1.2),
        lambda: nmea.Gga(talker=b"GP", latitude_deg=60.5, hdop=1.3),
    ),
    "Vtg": (
        lambda: nmea.Vtg(talker=b"GP", speed_kn=5.5),
        lambda: nmea.Vtg(talker=b"GP", speed_kn=5.6),
    ),
    "Hdt": (
        lambda: nmea.Hdt(talker=b"HE", heading_true_deg=12.5),
        lambda: nmea.Hdt(talker=b"GP", heading_true_deg=12.5),
    ),
    "Hdg": (
        lambda: nmea.Hdg(talker=b"HC", heading_magnetic_deg=98.3, variation_deg=-12.6),
        lambda: nmea.Hdg(talker=b"HC", heading_magnetic_deg=98.3, variation_deg=12.6),
    ),
    "Ttm": (
        lambda: _decode(_frame(TTM)),
        lambda: _decode(_frame(TTM.replace(b"TGT1", b"TGT2"))),
    ),
    "Tll": (
        lambda: _decode(_frame(TLL)),
        lambda: _decode(_frame(TLL.replace(b"4807.038", b"4807.039"))),
    ),
    "Rmc": (
        lambda: nmea.Rmc(talker=b"GP", speed_kn=22.4, magnetic_variation_deg=3.1),
        lambda: nmea.Rmc(talker=b"GP", speed_kn=22.4, magnetic_variation_deg=-3.1),
    ),
    "Gll": (
        lambda: nmea.Gll(talker=b"GP", latitude_deg=49.27, longitude_deg=-123.18),
        lambda: nmea.Gll(talker=b"GP", latitude_deg=49.27, longitude_deg=123.18),
    ),
    "Psxn": (
        lambda: nmea.Psxn(id=10, token=b"tok", roll_deg=1.5),
        lambda: nmea.Psxn(id=10, token=b"tok", heave_m=1.5),
    ),
    "Prdid": (
        lambda: nmea.Prdid.pitch_roll_heading(pitch_deg=1.0, roll_deg=2.0, heading_deg=3.0),
        lambda: nmea.Prdid.roll_pitch_heading(roll_deg=1.0, pitch_deg=2.0, heading_deg=3.0),
    ),
    "PrdidPitchRollHeading": (
        lambda: nmea.PrdidPitchRollHeading(pitch_deg=1.0, roll_deg=2.0, heading_deg=3.0),
        lambda: nmea.PrdidPitchRollHeading(pitch_deg=1.0, roll_deg=2.0, heading_deg=3.5),
    ),
    "PrdidRollPitchHeading": (
        lambda: nmea.PrdidRollPitchHeading(roll_deg=1.0, pitch_deg=2.0, heading_deg=3.0),
        lambda: nmea.PrdidRollPitchHeading(roll_deg=1.5, pitch_deg=2.0, heading_deg=3.0),
    ),
    "PrdidRaw": (
        lambda: nmea.PrdidRaw(fields=[b"1.0", b"2.0"]),
        lambda: nmea.PrdidRaw(fields=[b"1.0", b"2.0", b""]),
    ),
    "PsxnLayout": (
        lambda: nmea.PsxnLayout.from_str("rph"),
        lambda: nmea.PsxnLayout.from_str("rph1"),
    ),
    "DecodeOptions": (
        lambda: nmea.DecodeOptions().with_prdid_dialect(PrdidDialect.PITCH_ROLL_HEADING),
        lambda: nmea.DecodeOptions().with_prdid_dialect(PrdidDialect.ROLL_PITCH_HEADING),
    ),
    "PositionReportA": (
        lambda: ais.PositionReportA(mmsi=227006760, speed_over_ground_kn=12.3),
        lambda: ais.PositionReportA(mmsi=227006760, speed_over_ground_kn=12.4),
    ),
    "UtcDateTime": (
        lambda: ais.UtcDateTime(year=2026, month=12, day=31, hour=14, minute=31, second=59),
        lambda: ais.UtcDateTime(year=2026, month=12, day=31, hour=14, minute=59, second=31),
    ),
    "BaseStationReport": (
        lambda: ais.BaseStationReport(
            mmsi=2570008, utc_date_time=ais.UtcDateTime(year=2026, second=39)
        ),
        lambda: ais.BaseStationReport(
            mmsi=2570008, utc_date_time=ais.UtcDateTime(year=2026, second=40)
        ),
    ),
    "StaticAndVoyageA": (
        lambda: ais.StaticAndVoyageA(mmsi=227006760, vessel_name="MARLIN", draught_m=4.5),
        lambda: ais.StaticAndVoyageA(mmsi=227006760, vessel_name="MARLIN", draught_m=4.6),
    ),
    "SarAircraftPositionReport": (
        lambda: ais.SarAircraftPositionReport(mmsi=111232506, altitude_m=303),
        lambda: ais.SarAircraftPositionReport(mmsi=111232506, altitude_m=304),
    ),
    "PositionReportB": (
        lambda: ais.PositionReportB(mmsi=338087471, course_over_ground_deg=79.6),
        lambda: ais.PositionReportB(mmsi=338087471, course_over_ground_deg=79.7),
    ),
    "ExtendedPositionReportB": (
        lambda: ais.ExtendedPositionReportB(mmsi=338087471, vessel_name="MARLIN"),
        lambda: ais.ExtendedPositionReportB(mmsi=338087471, vessel_name="MARLIN", dte=True),
    ),
    "AidToNavigationReport": (
        lambda: ais.AidToNavigationReport(mmsi=992271001, name="E2192", latitude_deg=49.5),
        lambda: ais.AidToNavigationReport(mmsi=992271001, name="E2192", latitude_deg=49.6),
    ),
    "StaticDataB24A": (
        lambda: ais.StaticDataB24A(mmsi=338087471, vessel_name="MARLIN"),
        lambda: ais.StaticDataB24A(mmsi=338087471, vessel_name="MARLIN II"),
    ),
    "StaticDataB24B": (
        lambda: ais.StaticDataB24B(
            mmsi=338087471, extent=ais.Type24BExtent.MothershipMmsi(227006760)
        ),
        lambda: ais.StaticDataB24B(
            mmsi=338087471, extent=ais.Type24BExtent.MothershipMmsi(227006761)
        ),
    ),
    "SatelliteMessage": (
        lambda: ais.SatelliteMessage(mmsi=227006760, course_over_ground_deg=223),
        lambda: ais.SatelliteMessage(mmsi=227006760, course_over_ground_deg=224),
    ),
    "Other": (
        lambda: ais.Other(msg_type=22, raw_payload=b"\x58\x00", total_bits=12),
        lambda: ais.Other(msg_type=22, raw_payload=b"\x58\x00", total_bits=13),
    ),
    "AisMessage": (
        lambda: ais.AisMessage(
            is_own_ship=False, type_tag="type1", body=ais.PositionReportA(mmsi=227006760)
        ),
        lambda: ais.AisMessage(
            is_own_ship=False, type_tag="type1", body=ais.PositionReportA(mmsi=227006761)
        ),
    ),
    "TaggedAisMessage": (
        lambda: _tagged(tag_block(b"s:r1,c:1577836800")),
        lambda: _tagged(tag_block(b"s:r2,c:1577836800")),
    ),
    "DiscardedPartial": (lambda: _discarded_partial(3), lambda: _discarded_partial(4)),
    "St0601": (lambda: _local_set(60.1768), lambda: _local_set(60.1769)),
}


@pytest.mark.parametrize("name", sorted(ROWS))
def test_two_objects_that_hold_the_same_are_equal(name: str) -> None:
    make, _ = ROWS[name]
    one, other = make(), make()

    assert type(one).__name__ == name
    assert one is not other
    assert one == other
    assert not one != other


@pytest.mark.parametrize("name", sorted(ROWS))
def test_one_property_that_differs_makes_two_objects_unequal(name: str) -> None:
    make, make_different = ROWS[name]
    one, different = make(), make_different()

    assert type(different) is type(one)
    assert one != different
    assert not one == different


@pytest.mark.parametrize("name", sorted(set(ROWS) - set(MUTABLE)))
def test_equal_objects_hash_alike_and_stand_once_in_a_set(name: str) -> None:
    make, make_different = ROWS[name]
    # Both are kept: the hash of an object that was freed could be met
    # again by chance, at the same address.
    one, other = make(), make()

    assert hash(one) == hash(other)
    assert len({one, other, make_different()}) == 2


# ---------- what equal does not reach ----------


def test_a_binding_object_is_not_equal_to_its_dataclass_mirror() -> None:
    message = nmea.Hdt(talker=b"HE", heading_true_deg=12.5)
    mirror = to_dataclass(message)

    assert message != mirror
    assert mirror != message
    assert to_dataclass(nmea.Hdt(talker=b"HE", heading_true_deg=12.5)) == mirror


def test_a_binding_object_is_not_equal_to_one_of_another_class() -> None:
    # The two bodies of `Prdid` hold the same three numbers under other names.
    pitch_first = nmea.PrdidPitchRollHeading(pitch_deg=1.0, roll_deg=2.0, heading_deg=3.0)
    roll_first = nmea.PrdidRollPitchHeading(roll_deg=1.0, pitch_deg=2.0, heading_deg=3.0)

    assert pitch_first != roll_first
    assert nmea.Hdt(talker=b"HE", heading_true_deg=12.5) != 12.5


# ---------- floats ----------


def test_zero_and_negative_zero_are_equal_and_hash_alike() -> None:
    plus = nmea.Hdt(talker=b"HE", heading_true_deg=0.0)
    minus = nmea.Hdt(talker=b"HE", heading_true_deg=-0.0)

    assert plus == minus
    assert hash(plus) == hash(minus)


def test_a_message_that_holds_a_nan_is_unequal_to_itself() -> None:
    message = nmea.Hdt(talker=b"HE", heading_true_deg=float("nan"))

    assert message != message
    # A list looks at identity first, so the message is still found there.
    # A `set` hashes first, and the hash of a NaN is not stable.
    assert message in [message]


def test_a_message_built_from_a_decimal_equals_the_decoded_one() -> None:
    # Both hold the double nearest to 12.3: the decoder reads the wire
    # text to it, and the constructor keeps the double it is given.
    decoded = _decode(_frame(b"HEHDT,12.3,T"))
    built = nmea.Hdt(talker=b"HE", heading_true_deg=12.3)

    assert built.heading_true_deg.value == 12.3
    assert decoded == built
    assert hash(decoded) == hash(built)


def test_messages_built_from_two_close_doubles_are_unequal() -> None:
    # 0.1 + 0.2 and 0.3 are two doubles that part at the seventeenth
    # digit. A 32-bit float held them as one number.
    sum_of_two = nmea.Hdt(talker=b"HE", heading_true_deg=0.1 + 0.2)

    assert sum_of_two != nmea.Hdt(talker=b"HE", heading_true_deg=0.3)


# ---------- AisMessage and TaggedAisMessage ----------


def test_an_ais_message_compares_each_of_its_four_properties() -> None:
    def message(
        *,
        is_own_ship: bool = False,
        type_tag: ais.TypeTag = "type1",
        mmsi: int = 227006760,
        repeat_indicator: int = 0,
    ) -> ais.AisMessage:
        return ais.AisMessage(
            is_own_ship=is_own_ship,
            type_tag=type_tag,
            body=ais.PositionReportA(mmsi=mmsi),
            repeat_indicator=repeat_indicator,
        )

    assert message() == message()
    assert message() != message(is_own_ship=True)
    assert message() != message(type_tag="type2")
    assert message() != message(mmsi=227006761)
    assert message() != message(repeat_indicator=3)


def test_types_1_and_2_over_one_body_are_unequal_messages_with_equal_bodies() -> None:
    body = ais.PositionReportA(mmsi=227006760)
    type1 = ais.AisMessage(is_own_ship=False, type_tag="type1", body=body)
    type2 = ais.AisMessage(is_own_ship=False, type_tag="type2", body=body)

    assert type1 != type2
    assert type1.body == type2.body


def test_a_tagged_message_heard_through_two_receivers_is_unequal_with_equal_messages() -> None:
    first = _tagged(tag_block(b"s:r1,c:1577836800"))
    second = _tagged(tag_block(b"s:r2,c:1577836800"))

    assert isinstance(first, ais.TaggedAisMessage)
    assert isinstance(second, ais.TaggedAisMessage)
    assert first != second
    assert first.message == second.message


# ---------- the mutable class ----------


def test_a_local_set_has_no_hash() -> None:
    with pytest.raises(TypeError, match="unhashable type: 'marlin.klv.St0601'"):
        hash(_local_set(60.1768))


def test_a_local_set_is_unequal_once_a_property_is_set() -> None:
    one, other = _local_set(60.1768), _local_set(60.1768)
    assert one == other

    other.sensor_latitude_deg = None

    assert one != other


def test_a_decoded_local_set_equals_the_one_that_was_encoded() -> None:
    # Encoding scales 60.1768 to a wire count, so the decoded set holds the
    # nearest value the count can name; from there on nothing changes.
    decoded = klv.decode(klv.encode(_local_set(60.1768)))

    assert klv.decode(klv.encode(decoded)) == decoded
