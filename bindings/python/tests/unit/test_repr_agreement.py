"""A binding class's `repr()` prints every property under the property's name.

That holds for every class that has properties, unless the class is listed
here as printing another form, so a new class is held to it the day it is
exported.
"""

import ast
import dataclasses
import importlib

import pytest

import marlin.ais as ais
import marlin.klv as klv
import marlin.nmea as nmea
from marlin.ais import AisParser
from marlin.envelope import parse
from marlin.field import FieldState

from .ais_vectors import AIVDM_TYPE1, aivdm, tag_block
from .test_dataclass_agreement import binding_properties, mirror_classes, variant_classes
from .test_stub_agreement import STUBBED_MODULES, parse_stub

# The classes with properties whose `repr()` is not the list of them, and
# what each prints. A sum type is not here: it prints its variant form.
OTHER_FORMS = {
    "RawSentence": "a summary: it holds the bytes as sent",
    "TagBlock": "a summary: it holds the bytes as sent",
    "TagBlocks": "a summary: it holds the bytes as sent",
    "TagBlockGroup": "a summary: it holds its lines",
    "DiscardedGroup": "a summary: it holds its lines",
    "Packet": "a summary: it holds the bytes as sent",
    "ShipType": "its code, the one argument of its constructor",
    "TagBlockGroupAssembler": "the default text: a tool, whose properties are settings",
}


def classes_with_properties() -> dict[str, type]:
    """Every public binding class that has properties and is no sum type."""
    classes = {}
    for module_name in STUBBED_MODULES:
        module = importlib.import_module(module_name)
        for name in module.__all__:
            obj = getattr(module, name)
            if (
                isinstance(obj, type)
                and not issubclass(obj, Exception)
                and binding_properties(obj)
                and not variant_classes(obj)
            ):
                classes[name] = obj
    return classes


def stub_property_names(binding_class: type) -> list[str]:
    """The properties a class has in its stub, in the stub's order.

    An annotated name that starts with an underscore is no property:
    `__hash__: ClassVar[None]` says that the class has no hash.
    """
    for node in parse_stub(binding_class.__module__).body:
        if isinstance(node, ast.ClassDef) and node.name == binding_class.__name__:
            names = []
            for item in node.body:
                if isinstance(item, ast.AnnAssign) and isinstance(item.target, ast.Name):
                    if not item.target.id.startswith("_"):
                        names.append(item.target.id)
                elif isinstance(item, ast.FunctionDef) and any(
                    isinstance(d, ast.Name) and d.id == "property" for d in item.decorator_list
                ):
                    names.append(item.name)
            return names
    raise AssertionError(f"no stub has the class {binding_class.__name__}")


def property_names() -> dict[str, list[str]]:
    """Each class that prints every property, with the names in the order printed.

    The order is that of the class's dataclass mirror, and of its stub for a
    class with no dataclass mirror.
    """
    mirror_fields = {
        mirror.__qualname__: [field.name for field in dataclasses.fields(mirror)]
        for mirror in mirror_classes()
    }
    return {
        name: mirror_fields.get(name) or stub_property_names(binding_class)
        for name, binding_class in classes_with_properties().items()
        if name not in OTHER_FORMS
    }


def sentence(body: bytes) -> bytes:
    """`$`, the body, and the checksum of the body."""
    checksum = 0
    for byte in body:
        checksum ^= byte
    return b"$" + body + b"*%02X" % checksum


def decode_0183(body: bytes) -> object:
    parser = nmea.Nmea0183Parser.streaming()
    parser.feed(sentence(body) + b"\r\n")
    return parser.next_message()


def st0601() -> klv.St0601:
    local_set = klv.St0601(timestamp_us=7, version=11)
    local_set.sensor_latitude_deg = 59.5
    local_set.slant_range_m = FieldState.SenderError(0)
    return local_set


def tagged_ais_message() -> object:
    parser = AisParser.streaming()
    parser.feed(tag_block(b"s:r1") + AIVDM_TYPE1)
    return parser.next_tagged_message()


def discarded_partial() -> object:
    # A new first fragment on the channel and sequential id of a partial
    # replaces it.
    parser = AisParser.streaming()
    parser.feed(aivdm(2, 1, 3, "A", b"XXXXXXX", 0))
    parser.feed(aivdm(2, 1, 3, "A", b"XXXXXXX", 0))
    with pytest.raises(
        ais.PartialDiscardedError, match=r"replaced, fragments held: 1"
    ) as raised:
        parser.next_message()
    return raised.value.partial


def instances() -> list[object]:
    """One instance of each class that prints every property."""
    dimensions = ais.Dimensions(to_bow_m=FieldState.AtLeast(511), to_stern_m=20)
    static_24a = ais.StaticDataB24A(mmsi=257000001, vessel_name="EVER GIVEN")
    utc_time = nmea.UtcTime(9, 27, 50, 123)
    utc_date = nmea.UtcDate(1, 2, 26)
    return [
        dimensions,
        ais.Eta(month=2, day=1, hour=9, minute=27),
        ais.UtcDateTime(year=2026, month=2, day=1, hour=9, minute=27, second=50),
        ais.ManufacturerId(mnemonic_code="SMT", unit_model_code=1),
        ais.PositionReportA(
            mmsi=257000002,
            navigation_status=ais.NavStatus.MOORED,
            rate_of_turn=ais.RateOfTurn.NoIndicator(ais.TurnDirection.LEFT),
            speed_over_ground_kn=FieldState.AtLeast(102.5),
            latitude_deg=48.5,
            timestamp=ais.Timestamp.Second(42),
            raim=True,
        ),
        ais.StaticAndVoyageA(
            mmsi=257000003,
            vessel_name="EVER GIVEN",
            ship_type=ais.ShipType(70),
            dimensions=dimensions,
            eta=ais.Eta(month=2, day=1),
            draught_m=12.5,
        ),
        ais.BaseStationReport(
            mmsi=2570008,
            utc_date_time=ais.UtcDateTime(year=2026, month=2, day=1),
            longitude_deg=10.25,
            epfd=ais.EpfdType.SURVEYED,
            transmission_control=ais.TransmissionControl.REQUEST,
        ),
        ais.SarAircraftPositionReport(
            mmsi=111257004, altitude_m=300, altitude_sensor=ais.AltitudeSensor.BAROMETRIC
        ),
        ais.PositionReportB(mmsi=257000005, longitude_deg=10.25, class_b_cs_flag=True),
        ais.ExtendedPositionReportB(mmsi=257000006, vessel_name="X", dimensions=dimensions),
        ais.AidToNavigationReport(
            mmsi=992570007,
            aton_type=ais.AtonType.REFERENCE_POINT,
            name="NORTH CARDINAL",
            label="NC",
            off_position=True,
        ),
        static_24a,
        ais.StaticDataB24B(
            mmsi=257000008,
            manufacturer_id=ais.ManufacturerId(mnemonic_code="SMT", unit_serial_number=479239),
            call_sign="LAXY",
            extent=ais.Type24BExtent.MothershipMmsi(257000009),
        ),
        ais.SatelliteMessage(
            mmsi=257000010,
            navigation_status=ais.NavStatus.MOORED,
            speed_over_ground_kn=FieldState.AtLeast(62),
            position_latency=ais.PositionLatency.GREATER_THAN_5_SECONDS,
        ),
        ais.Other(msg_type=8, raw_payload=b"\x01\xfe", total_bits=16),
        ais.AisMessage(is_own_ship=True, type_tag="type24a", body=static_24a, repeat_indicator=3),
        tagged_ais_message(),
        utc_time,
        utc_date,
        nmea.Gga(
            talker=b"GP", utc_time=utc_time, latitude_deg=48.5, fix_quality=nmea.GgaFixQuality.GPS_FIX
        ),
        nmea.Vtg(talker=b"GP", speed_kn=5.5, mode=nmea.VtgMode.AUTONOMOUS),
        nmea.Hdt(talker=b"HE", heading_true_deg=12.5),
        nmea.Hdg(talker=b"HC", heading_magnetic_deg=98.5, variation_deg=-12.5),
        decode_0183(b"RATTM,12,1.5,45.5,T,7.5,90.5,R,2.5,-11.0,S,TGT1,T,R,123519.00,R"),
        decode_0183(b"RATLL,7,4807.038,N,01131.000,E,TGT7,123519,T,R"),
        nmea.Rmc(talker=None, status=nmea.DataStatus.ACTIVE, speed_kn=5.5, utc_date=utc_date),
        nmea.Gll(talker=b"GP", longitude_deg=-10.25, status=nmea.DataStatus.VOID),
        nmea.Unknown(talker=b"GP", sentence_type="XYZ"),
        nmea.Psxn(id=23, token=b"1.5", roll_deg=1.5, heave_m=-0.25),
        nmea.PrdidPitchRollHeading(pitch_deg=1.0, roll_deg=-0.5, heading_deg=180.0),
        nmea.PrdidRollPitchHeading(roll_deg=-0.5, pitch_deg=1.0, heading_deg=180.0),
        nmea.PrdidRaw(fields=[b"+01.0", b"-00.5"]),
        nmea.Prdid.pitch_roll_heading(pitch_deg=1.0, roll_deg=-0.5, heading_deg=180.0),
        st0601(),
        klv.tags()[0],
        parse(tag_block(b"g:2-3-5649") + sentence(b"GPGGA,1")).tag_blocks.grouping(),
        discarded_partial(),
    ]


PROPERTY_NAMES = property_names()
INSTANCES = {type(obj).__name__: obj for obj in instances()}


def test_every_class_listed_as_printing_another_form_has_properties() -> None:
    assert set(OTHER_FORMS) <= set(classes_with_properties())


def test_every_class_that_prints_its_properties_has_an_instance() -> None:
    assert sorted(INSTANCES) == sorted(PROPERTY_NAMES)


@pytest.mark.parametrize("class_name", sorted(PROPERTY_NAMES))
def test_repr_names_every_property_and_prints_its_value(class_name: str) -> None:
    obj = INSTANCES[class_name]
    names = PROPERTY_NAMES[class_name]

    assert set(names) == binding_properties(type(obj))
    printed = ", ".join(f"{name}={getattr(obj, name)!r}" for name in names)
    assert repr(obj) == f"{class_name}({printed})"
