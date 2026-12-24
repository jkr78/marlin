"""Unit tests for AIS data enums, value types, sum types and messages."""

from __future__ import annotations

import re
import sys
from collections.abc import Callable
from typing import get_args
from unittest.mock import patch

import pytest

from marlin.ais import (
    AidToNavigationReport,
    AisCorrection,
    AisDecodeOptions,
    AisError,
    AisMessage,
    AisMessageBody,
    AisParser,
    AisVersion,
    AltitudeSensor,
    AtonType,
    BaseStationReport,
    BitReader,
    ClockMode,
    Dimensions,
    DiscardedPartial,
    EpfdType,
    Eta,
    ExtendedPositionReportB,
    HazardCategory,
    LongPayload,
    LongRangePositionReport,
    ManoeuvreIndicator,
    ManufacturerId,
    NavStatus,
    Other,
    PartialDiscardedError,
    PositioningStatus,
    PositionReportA,
    PositionReportB,
    RateOfTurn,
    ReassemblyError,
    SarAircraftPositionReport,
    ShipCategory,
    ShipSubtype,
    ShipType,
    ShortPayload,
    StaticAndVoyageA,
    StaticDataB24A,
    StaticDataB24B,
    Timestamp,
    TransmitPower,
    TurnDirection,
    Type24BExtent,
    TypeTag,
    VdesCapabilities,
)
from marlin.dataclasses import AisMessage as AisMessageMirror
from marlin.dataclasses import to_dataclass
from marlin.envelope import DiscardCause, EnvelopeError
from marlin.field import FieldState
from marlin.nmea import Hdt

from .ais_vectors import (
    AIVDM_TYPE1,
    AIVDM_TYPE1_EDITION_6,
    AIVDM_TYPE1_INVALID_AND_OVER_RANGE,
    AIVDM_TYPE1_REPEAT_INDICATOR_2,
    AIVDM_TYPE1_ROT_MINUS_127,
    AIVDM_TYPE1_ROT_PLUS_127,
    AIVDM_TYPE2_GPSD,
    AIVDM_TYPE3_GPSD,
    AIVDM_TYPE4_GPSD,
    AIVDM_TYPE4,
    AIVDM_TYPE5_FRAG1,
    AIVDM_TYPE5_FRAG2,
    AIVDM_TYPE9_GPSD_T9_2,
    AIVDM_TYPE18_LOW_POWER,
    AIVDM_TYPE19_GPSD,
    AIVDM_TYPE21_GPSD_T21_1_FRAG1,
    AIVDM_TYPE21_GPSD_T21_1_FRAG2,
    AIVDM_TYPE21_LABEL,
    AIVDM_TYPE24A_GPSD,
    AIVDM_TYPE24B_AUXILIARY_CRAFT,
    AIVDM_TYPE24B_EDITION_6,
    AIVDM_TYPE24B_MANUFACTURER_ID,
    AIVDM_TYPE24B_SHIP_TYPE_100,
    AIVDM_TYPE8,
    AIVDM_TYPE11,
    AIVDM_TYPE18_162_BITS,
    AIVDM_TYPE27,
    AIVDM_TYPE27_168_BITS,
    aivdm,
    tag_block,
)

# ---------- int-backed enums ----------


def test_nav_status_values() -> None:
    # Every member is pinned to its wire code. Code 15 (not defined) is the
    # not-available field state and 9, 10 and 13 are the invalid field
    # state on the message, so no member has those codes.
    assert int(NavStatus.UNDERWAY) == 0
    assert int(NavStatus.AT_ANCHOR) == 1
    assert int(NavStatus.NOT_UNDER_COMMAND) == 2
    assert int(NavStatus.RESTRICTED_MANOEUVRABILITY) == 3
    assert int(NavStatus.CONSTRAINED_BY_DRAUGHT) == 4
    assert int(NavStatus.MOORED) == 5
    assert int(NavStatus.AGROUND) == 6
    assert int(NavStatus.ENGAGED_IN_FISHING) == 7
    assert int(NavStatus.UNDERWAY_SAILING) == 8
    assert int(NavStatus.TOWING_ASTERN) == 11
    assert int(NavStatus.PUSHING_AHEAD_OR_TOWING_ALONGSIDE) == 12
    assert int(NavStatus.AIS_SART_ACTIVE) == 14
    assert not hasattr(NavStatus, "NOT_DEFINED")
    # Code 0 was UNDERWAY_USING_ENGINE while edition 5 gave it so.
    assert not hasattr(NavStatus, "UNDERWAY_USING_ENGINE")


def test_manoeuvre_indicator_values() -> None:
    # Code 0 is not available and code 3 is invalid on the message.
    assert int(ManoeuvreIndicator.NO_SPECIAL) == 1
    assert int(ManoeuvreIndicator.SPECIAL) == 2
    assert not hasattr(ManoeuvreIndicator, "NOT_AVAILABLE")
    assert not hasattr(ManoeuvreIndicator, "RESERVED")


def test_turn_direction_values() -> None:
    # Enum discriminants, not wire codes: the wire carries raw ROT ±127.
    assert int(TurnDirection.RIGHT) == 0
    assert int(TurnDirection.LEFT) == 1
    assert TurnDirection.RIGHT != TurnDirection.LEFT


def test_positioning_status_values_are_the_timestamp_wire_codes() -> None:
    assert int(PositioningStatus.MANUAL_INPUT) == 61
    assert int(PositioningStatus.DEAD_RECKONING) == 62
    assert int(PositioningStatus.INOPERATIVE) == 63


def test_altitude_sensor_values() -> None:
    # Wire codes of the one-bit Table 57 altitude-sensor field.
    assert int(AltitudeSensor.GNSS) == 0
    assert int(AltitudeSensor.BAROMETRIC) == 1
    assert AltitudeSensor.GNSS != AltitudeSensor.BAROMETRIC


def test_transmit_power_values() -> None:
    # Wire codes of the one-bit field edition 6 took from the spare bits
    # of Types 1 to 3 and 18.
    assert int(TransmitPower.HIGH) == 0
    assert int(TransmitPower.LOW) == 1
    assert TransmitPower.HIGH != TransmitPower.LOW


def test_vdes_capabilities_values() -> None:
    # Wire codes of the two-bit field edition 6 took from the spare bits
    # of Type 24 Part B: all four named.
    assert int(VdesCapabilities.AIS_ONLY) == 0
    assert int(VdesCapabilities.ASM) == 1
    assert int(VdesCapabilities.ASM_VDE_TER) == 2
    assert int(VdesCapabilities.ASM_VDE_TER_VDE_SAT) == 3


def test_aton_type_values() -> None:
    # Wire codes of the 5-bit Table 72 field: 0 to 31, all 32 named.
    assert int(AtonType.NOT_SPECIFIED) == 0
    assert int(AtonType.RACON_OR_MATON) == 2
    assert int(AtonType.FIXED_STRUCTURE) == 3
    # The two were RACON and FIXED_STRUCTURE_OFFSHORE while edition 5
    # gave them so.
    assert not hasattr(AtonType, "RACON")
    assert not hasattr(AtonType, "FIXED_STRUCTURE_OFFSHORE")
    assert int(AtonType.LIGHT_WITHOUT_SECTORS) == 5
    assert int(AtonType.BEACON_SPECIAL_MARK) == 19
    assert int(AtonType.CARDINAL_MARK_NORTH) == 20
    assert int(AtonType.LIGHT_VESSEL) == 31
    members = [getattr(AtonType, n) for n in dir(AtonType) if n.isupper()]
    assert sorted(int(m) for m in members if isinstance(m, AtonType)) == list(
        range(32)
    )


def test_ais_enums_are_hashable() -> None:
    # The stubs declare __hash__ on every int-backed enum; pin it at
    # runtime so the enums work as set members and dict keys.
    members = {
        NavStatus.MOORED,
        ManoeuvreIndicator.SPECIAL,
        TurnDirection.LEFT,
        PositioningStatus.DEAD_RECKONING,
        AltitudeSensor.BAROMETRIC,
        TransmitPower.LOW,
        VdesCapabilities.ASM,
        AtonType.LIGHT_VESSEL,
        EpfdType.GALILEO,
        AisVersion.ITU1371V5,
        ShipCategory.TANKER,
        HazardCategory.X,
        ShipSubtype.FERRY,
    }
    assert len(members) == 13
    assert NavStatus.MOORED in members
    assert hash(NavStatus.MOORED) == hash(NavStatus.MOORED)


def test_epfd_type_values() -> None:
    # Code 0 is not available and 10 and 11 are invalid on the message,
    # so no member has those codes.
    assert int(EpfdType.GPS) == 1
    assert int(EpfdType.GLONASS) == 2
    assert int(EpfdType.COMBINED_GNSS) == 3
    assert int(EpfdType.LORAN) == 4
    assert int(EpfdType.CHAYKA) == 5
    assert int(EpfdType.INTEGRATED_NAVIGATION) == 6
    assert int(EpfdType.SURVEYED) == 7
    assert int(EpfdType.GALILEO) == 8
    assert int(EpfdType.BDS) == 9
    assert int(EpfdType.INTEGRATED_PNT) == 12
    assert int(EpfdType.INERTIAL_NAVIGATION) == 13
    assert int(EpfdType.TERRESTRIAL_RADIO_NAVIGATION) == 14
    assert int(EpfdType.INTERNAL_GNSS) == 15
    assert not hasattr(EpfdType, "UNDEFINED")
    # Codes 3 and 4 were COMBINED_GPS_GLONASS and LORAN_C while edition 5
    # gave them so.
    assert not hasattr(EpfdType, "COMBINED_GPS_GLONASS")
    assert not hasattr(EpfdType, "LORAN_C")


def test_ais_version_values() -> None:
    assert int(AisVersion.ITU1371V1) == 0
    assert int(AisVersion.ITU1371V3) == 1
    assert int(AisVersion.ITU1371V5) == 2
    assert int(AisVersion.ITU1371V6) == 3
    # Code 3 was FUTURE while edition 5 gave it as a future edition.
    assert not hasattr(AisVersion, "FUTURE")


# ---------- Dimensions, Eta and ManufacturerId ----------


def test_dimensions_fields_are_field_states() -> None:
    d = Dimensions(to_bow_m=10, to_stern_m=20, to_port_m=3, to_starboard_m=4)
    assert d.to_bow_m == FieldState.Value(10)
    assert d.to_stern_m == FieldState.Value(20)
    assert d.to_port_m == FieldState.Value(3)
    assert d.to_starboard_m == FieldState.Value(4)


def test_dimensions_default_to_not_available() -> None:
    d = Dimensions()
    assert d.to_bow_m == FieldState.NotAvailable()
    assert d.to_stern_m == FieldState.NotAvailable()
    assert d.to_port_m == FieldState.NotAvailable()
    assert d.to_starboard_m == FieldState.NotAvailable()


def test_dimensions_accept_a_field_state_and_none() -> None:
    d = Dimensions(to_bow_m=FieldState.AtLeast(511), to_stern_m=None)
    assert d.to_bow_m == FieldState.AtLeast(511)
    assert d.to_stern_m == FieldState.NotAvailable()
    assert repr(d) == (
        "Dimensions(to_bow_m=FieldState.AtLeast(511), "
        "to_stern_m=FieldState.NotAvailable(), to_port_m=FieldState.NotAvailable(), "
        "to_starboard_m=FieldState.NotAvailable())"
    )


def test_dimensions_frozen() -> None:
    d = Dimensions(to_bow_m=10)
    with pytest.raises(
        AttributeError,
        match="attribute 'to_bow_m' of 'marlin.ais.Dimensions' objects is not writable",
    ):
        d.to_bow_m = 20  # type: ignore[misc, assignment]


def test_dimensions_eq_hash() -> None:
    a = Dimensions(to_bow_m=10, to_stern_m=20, to_port_m=3, to_starboard_m=4)
    b = Dimensions(to_bow_m=10, to_stern_m=20, to_port_m=3, to_starboard_m=4)
    assert a == b
    assert hash(a) == hash(b)
    assert a != Dimensions(to_bow_m=FieldState.AtLeast(10), to_stern_m=20, to_port_m=3, to_starboard_m=4)


def test_eta_fields_are_field_states() -> None:
    e = Eta(month=3, day=15, hour=12, minute=30)
    assert e.month == FieldState.Value(3)
    assert e.day == FieldState.Value(15)
    assert e.hour == FieldState.Value(12)
    assert e.minute == FieldState.Value(30)


def test_eta_default_to_not_available() -> None:
    e = Eta()
    assert e.month == FieldState.NotAvailable()
    assert e.day == FieldState.NotAvailable()
    assert e.hour == FieldState.NotAvailable()
    assert e.minute == FieldState.NotAvailable()


def test_eta_eq_hash() -> None:
    a = Eta(month=3, day=15, hour=12, minute=30)
    b = Eta(month=3, day=15, hour=12, minute=30)
    assert a == b
    assert hash(a) == hash(b)
    assert Eta(month=FieldState.Invalid(13)) != Eta()


def test_manufacturer_id_fields_are_field_states() -> None:
    m = ManufacturerId(mnemonic_code="SMT", unit_model_code=1, unit_serial_number=479239)
    assert m.mnemonic_code == FieldState.Value("SMT")
    assert m.unit_model_code == FieldState.Value(1)
    assert m.unit_serial_number == FieldState.Value(479239)
    assert repr(m) == (
        "ManufacturerId(mnemonic_code=FieldState.Value('SMT'), "
        "unit_model_code=FieldState.Value(1), unit_serial_number=FieldState.Value(479239))"
    )


def test_manufacturer_id_default_to_not_available() -> None:
    m = ManufacturerId()
    assert m.mnemonic_code == FieldState.NotAvailable()
    assert m.unit_model_code == FieldState.NotAvailable()
    assert m.unit_serial_number == FieldState.NotAvailable()


def test_manufacturer_id_eq_hash() -> None:
    a = ManufacturerId(mnemonic_code="SMT", unit_model_code=1, unit_serial_number=479239)
    b = ManufacturerId(mnemonic_code="SMT", unit_model_code=1, unit_serial_number=479239)
    assert a == b
    assert hash(a) == hash(b)
    assert ManufacturerId(mnemonic_code="SMT") != ManufacturerId()


# ---------- the three sum types ----------


def test_rate_of_turn_variant_classes() -> None:
    measured = RateOfTurn.DegPerMin(19.7)
    status = RateOfTurn.NoIndicator(TurnDirection.RIGHT)
    assert isinstance(measured, RateOfTurn)
    assert isinstance(measured, RateOfTurn.DegPerMin)
    assert not isinstance(measured, RateOfTurn.NoIndicator)
    assert isinstance(status, RateOfTurn.NoIndicator)
    assert measured.deg_per_min == pytest.approx(19.7)
    assert status.direction == TurnDirection.RIGHT
    assert RateOfTurn.DegPerMin.__match_args__ == ("deg_per_min",)
    assert RateOfTurn.NoIndicator.__match_args__ == ("direction",)
    assert type(measured).__name__ == "DegPerMin"
    assert type(measured).__qualname__ == "RateOfTurn.DegPerMin"
    assert RateOfTurn.DegPerMin.__module__ == "marlin.ais"


def test_rate_of_turn_eq_hash_repr() -> None:
    assert RateOfTurn.DegPerMin(1.5) == RateOfTurn.DegPerMin(1.5)
    assert RateOfTurn.DegPerMin(1.5) != RateOfTurn.DegPerMin(1.25)
    assert RateOfTurn.NoIndicator(TurnDirection.LEFT) == RateOfTurn.NoIndicator(TurnDirection.LEFT)
    assert RateOfTurn.NoIndicator(TurnDirection.LEFT) != RateOfTurn.NoIndicator(TurnDirection.RIGHT)
    assert RateOfTurn.DegPerMin(0.0) != RateOfTurn.NoIndicator(TurnDirection.LEFT)
    assert hash(RateOfTurn.DegPerMin(1.5)) == hash(RateOfTurn.DegPerMin(1.5))
    assert len({RateOfTurn.DegPerMin(1.5), RateOfTurn.DegPerMin(1.5), RateOfTurn.NoIndicator(TurnDirection.LEFT)}) == 2
    assert repr(RateOfTurn.DegPerMin(1.5)) == "RateOfTurn.DegPerMin(1.5)"
    assert repr(RateOfTurn.NoIndicator(TurnDirection.LEFT)) == "RateOfTurn.NoIndicator(TurnDirection.LEFT)"


def test_rate_of_turn_base_is_not_instantiable() -> None:
    with pytest.raises(TypeError, match="cannot create 'marlin.ais.RateOfTurn' instances"):
        RateOfTurn()


def test_timestamp_variant_classes() -> None:
    second = Timestamp.Second(42)
    status = Timestamp.PositioningStatus(PositioningStatus.DEAD_RECKONING)
    assert isinstance(second, Timestamp)
    assert isinstance(second, Timestamp.Second)
    assert isinstance(status, Timestamp.PositioningStatus)
    assert second.second == 42
    assert status.status == PositioningStatus.DEAD_RECKONING
    assert Timestamp.Second.__match_args__ == ("second",)
    assert Timestamp.PositioningStatus.__match_args__ == ("status",)
    # The variant class and the enum share a name but not a qualified name.
    assert type(status).__name__ == "PositioningStatus"
    assert type(status).__qualname__ == "Timestamp.PositioningStatus"
    assert type(status) is not PositioningStatus  # type: ignore[comparison-overlap]


def test_timestamp_eq_hash_repr() -> None:
    assert Timestamp.Second(42) == Timestamp.Second(42)
    assert Timestamp.Second(42) != Timestamp.Second(41)
    assert Timestamp.PositioningStatus(PositioningStatus.INOPERATIVE) == Timestamp.PositioningStatus(PositioningStatus.INOPERATIVE)
    assert Timestamp.Second(61) != Timestamp.PositioningStatus(PositioningStatus.MANUAL_INPUT)
    assert hash(Timestamp.Second(42)) == hash(Timestamp.Second(42))
    assert repr(Timestamp.Second(42)) == "Timestamp.Second(42)"
    assert repr(Timestamp.PositioningStatus(PositioningStatus.MANUAL_INPUT)) == "Timestamp.PositioningStatus(PositioningStatus.MANUAL_INPUT)"


def test_timestamp_base_is_not_instantiable() -> None:
    with pytest.raises(TypeError, match="cannot create 'marlin.ais.Timestamp' instances"):
        Timestamp()


def test_type24b_extent_variant_classes() -> None:
    dims = Dimensions(to_bow_m=30, to_stern_m=10, to_port_m=5, to_starboard_m=3)
    extent = Type24BExtent.Dimensions(dims)
    mother = Type24BExtent.MothershipMmsi(211000123)
    assert isinstance(extent, Type24BExtent)
    assert isinstance(extent, Type24BExtent.Dimensions)
    assert isinstance(mother, Type24BExtent.MothershipMmsi)
    assert extent.dimensions == dims
    assert mother.mmsi == 211000123
    assert Type24BExtent.Dimensions.__match_args__ == ("dimensions",)
    assert Type24BExtent.MothershipMmsi.__match_args__ == ("mmsi",)
    # The variant class and the value type share a name but not a qualified name.
    assert type(extent).__name__ == "Dimensions"
    assert type(extent).__qualname__ == "Type24BExtent.Dimensions"
    assert type(extent) is not Dimensions  # type: ignore[comparison-overlap]


def test_type24b_extent_eq_hash_repr() -> None:
    assert Type24BExtent.Dimensions(Dimensions(to_bow_m=1)) == Type24BExtent.Dimensions(Dimensions(to_bow_m=1))
    assert Type24BExtent.Dimensions(Dimensions(to_bow_m=1)) != Type24BExtent.Dimensions(Dimensions(to_bow_m=2))
    assert Type24BExtent.MothershipMmsi(1) == Type24BExtent.MothershipMmsi(1)
    assert Type24BExtent.MothershipMmsi(1) != Type24BExtent.Dimensions(Dimensions())
    assert hash(Type24BExtent.MothershipMmsi(1)) == hash(Type24BExtent.MothershipMmsi(1))
    assert hash(Type24BExtent.Dimensions(Dimensions(to_bow_m=1))) == hash(Type24BExtent.Dimensions(Dimensions(to_bow_m=1)))
    assert repr(Type24BExtent.MothershipMmsi(211000123)) == "Type24BExtent.MothershipMmsi(211000123)"
    assert repr(Type24BExtent.Dimensions(Dimensions())) == (
        "Type24BExtent.Dimensions(Dimensions(to_bow_m=FieldState.NotAvailable(), "
        "to_stern_m=FieldState.NotAvailable(), to_port_m=FieldState.NotAvailable(), "
        "to_starboard_m=FieldState.NotAvailable()))"
    )


def test_type24b_extent_base_is_not_instantiable() -> None:
    with pytest.raises(TypeError, match="cannot create 'marlin.ais.Type24BExtent' instances"):
        Type24BExtent()


# ---------- message constructors ----------


def test_position_report_a_shape() -> None:
    p = PositionReportA(
        mmsi=123456789,
        navigation_status=NavStatus.UNDERWAY,
        latitude_deg=48.5,
        longitude_deg=11.5,
        speed_over_ground_kn=12.4,
        true_heading_deg=90,
        timestamp=Timestamp.Second(7),
    )
    assert p.mmsi == 123456789
    assert p.navigation_status == FieldState.Value(NavStatus.UNDERWAY)
    assert p.latitude_deg.value == pytest.approx(48.5)
    assert p.longitude_deg.value == pytest.approx(11.5)
    assert p.speed_over_ground_kn.value == pytest.approx(12.4)
    assert p.true_heading_deg == FieldState.Value(90)
    assert p.timestamp == FieldState.Value(Timestamp.Second(7))
    # Field-state keywords default to NotAvailable(), plain ones to false / 0:
    assert p.rate_of_turn == FieldState.NotAvailable()
    assert p.course_over_ground_deg == FieldState.NotAvailable()
    assert p.special_manoeuvre == FieldState.NotAvailable()
    assert p.transmit_power == TransmitPower.HIGH
    assert p.position_accuracy is False
    assert p.raim is False
    assert p.radio_status == 0
    assert not hasattr(p, "turn_direction")
    assert PositionReportA(transmit_power=TransmitPower.LOW).transmit_power == TransmitPower.LOW


def test_position_report_a_all_defaults() -> None:
    p = PositionReportA()
    assert p.mmsi == 0
    assert p.navigation_status == FieldState.NotAvailable()
    assert p.rate_of_turn == FieldState.NotAvailable()
    assert p.timestamp == FieldState.NotAvailable()
    assert p.special_manoeuvre == FieldState.NotAvailable()


def test_position_report_a_field_state_coercion() -> None:
    # A FieldState passes through, a bare value is Value, None is NotAvailable().
    p = PositionReportA(
        speed_over_ground_kn=FieldState.AtLeast(102.2),
        rate_of_turn=RateOfTurn.NoIndicator(TurnDirection.LEFT),
        navigation_status=FieldState.Invalid(9),
        latitude_deg=None,
    )
    assert p.speed_over_ground_kn == FieldState.AtLeast(102.2)
    assert p.rate_of_turn == FieldState.Value(RateOfTurn.NoIndicator(TurnDirection.LEFT))
    assert p.navigation_status == FieldState.Invalid(9)
    assert p.latitude_deg == FieldState.NotAvailable()


def test_position_report_a_rejects_a_wrong_typed_payload() -> None:
    with pytest.raises(TypeError, match="'str' object is not an instance of 'NavStatus'"):
        PositionReportA(navigation_status="moored")  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="'int' object is not an instance of 'Timestamp'"):
        PositionReportA(timestamp=40)  # type: ignore[arg-type]


def test_ship_category_values() -> None:
    # The int value is the lowest Table 51 code of the ship category.
    assert int(ShipCategory.SPECIAL_PURPOSE) == 1
    assert int(ShipCategory.SUPPORT) == 10
    assert int(ShipCategory.WING_IN_GROUND) == 20
    assert int(ShipCategory.FISHING) == 30
    assert int(ShipCategory.TOWING) == 31
    assert int(ShipCategory.TOWING_LARGE) == 32
    assert int(ShipCategory.DREDGING) == 33
    assert int(ShipCategory.DIVING) == 34
    assert int(ShipCategory.MILITARY) == 35
    assert int(ShipCategory.SAILING) == 36
    assert int(ShipCategory.PLEASURE_CRAFT) == 37
    assert int(ShipCategory.TRAWLER) == 38
    assert int(ShipCategory.PATROL_VESSEL) == 39
    assert int(ShipCategory.HIGH_SPEED_CRAFT) == 40
    assert int(ShipCategory.PILOT_VESSEL) == 50
    assert int(ShipCategory.SEARCH_AND_RESCUE) == 51
    assert int(ShipCategory.TUG) == 52
    assert int(ShipCategory.PORT_TENDER) == 53
    assert int(ShipCategory.ANTI_POLLUTION) == 54
    assert int(ShipCategory.LAW_ENFORCEMENT) == 55
    assert int(ShipCategory.LOCAL_VESSEL) == 56
    assert int(ShipCategory.MEDICAL_TRANSPORT) == 58
    assert int(ShipCategory.NON_COMBATANT) == 59
    assert int(ShipCategory.PASSENGER) == 60
    assert int(ShipCategory.CARGO) == 70
    assert int(ShipCategory.TANKER) == 80
    assert int(ShipCategory.OTHER) == 90


def test_hazard_category_values() -> None:
    # The int value is the second digit of the Table 51 code.
    assert int(HazardCategory.X) == 1
    assert int(HazardCategory.Y) == 2
    assert int(HazardCategory.Z) == 3
    assert int(HazardCategory.OS) == 4


def test_ship_subtype_values() -> None:
    # The int value is the Table 51 code that names the ship subtype.
    assert int(ShipSubtype.RESEARCH_VESSEL) == 1
    assert int(ShipSubtype.TRAINING_VESSEL) == 2
    assert int(ShipSubtype.GOVERNMENT_SHIP) == 3
    assert int(ShipSubtype.ICE_BREAKER) == 4
    assert int(ShipSubtype.BUOY_TENDER) == 5
    assert int(ShipSubtype.CABLE_LAYER) == 6
    assert int(ShipSubtype.PIPE_LAYER) == 7
    assert int(ShipSubtype.FPSO) == 11
    assert int(ShipSubtype.FISH_FACTORY_SHIP) == 12
    assert int(ShipSubtype.FISH_FARM_SUPPORT_VESSEL) == 13
    assert int(ShipSubtype.OFFSHORE_SUPPORT_VESSEL) == 14
    assert int(ShipSubtype.CONSTRUCTION_VESSEL) == 17
    assert int(ShipSubtype.CREW_BOAT) == 18
    assert int(ShipSubtype.HIGH_SPEED_PASSENGER_CRAFT) == 45
    assert int(ShipSubtype.HIGH_SPEED_RO_RO_SHIP) == 46
    assert int(ShipSubtype.CRUISE_SHIP) == 65
    assert int(ShipSubtype.FERRY) == 66
    assert int(ShipSubtype.EXCURSION_SHIP) == 67
    assert int(ShipSubtype.BULK_CARRIER) == 75
    assert int(ShipSubtype.CONTAINER_SHIP) == 76
    assert int(ShipSubtype.RO_RO_CARRIER) == 77
    assert int(ShipSubtype.LANDING_CRAFT) == 78
    assert int(ShipSubtype.NON_HAZARDOUS_CARRIER) == 85
    assert int(ShipSubtype.TUG_AND_TANK_BARGE) == 86


def test_ship_type_category_and_hazard() -> None:
    cargo = ShipType(70)
    assert cargo.code == 70
    assert cargo.category == ShipCategory.CARGO
    assert cargo.hazard is None

    tanker_carrying_x = ShipType(81)
    assert tanker_carrying_x.category == ShipCategory.TANKER
    assert tanker_carrying_x.hazard == HazardCategory.X
    assert tanker_carrying_x.subtype is None

    # 30..=39 and 50..=59 are assigned code by code and state no hazard
    # category; 56 and 57 share one ship category.
    fishing = ShipType(30)
    assert fishing.category == ShipCategory.FISHING
    assert fishing.hazard is None
    assert ShipType(38).category == ShipCategory.TRAWLER
    assert ShipType(39).category == ShipCategory.PATROL_VESSEL
    assert ShipType(56).category == ShipCategory.LOCAL_VESSEL
    assert ShipType(57).category == ShipCategory.LOCAL_VESSEL


def test_ship_type_subtype_within_its_ship_category() -> None:
    ice_breaker = ShipType(4)
    assert ice_breaker.category == ShipCategory.SPECIAL_PURPOSE
    assert ice_breaker.subtype == ShipSubtype.ICE_BREAKER
    assert ice_breaker.hazard is None

    crew_boat = ShipType(18)
    assert crew_boat.category == ShipCategory.SUPPORT
    assert crew_boat.subtype == ShipSubtype.CREW_BOAT

    assert ShipType(46).category == ShipCategory.HIGH_SPEED_CRAFT
    assert ShipType(46).subtype == ShipSubtype.HIGH_SPEED_RO_RO_SHIP
    assert ShipType(65).category == ShipCategory.PASSENGER
    assert ShipType(65).subtype == ShipSubtype.CRUISE_SHIP
    assert ShipType(76).category == ShipCategory.CARGO
    assert ShipType(76).subtype == ShipSubtype.CONTAINER_SHIP
    assert ShipType(85).category == ShipCategory.TANKER
    assert ShipType(85).subtype == ShipSubtype.NON_HAZARDOUS_CARRIER

    # "All ships of this type", "no additional information" and the
    # codes of 30..=39 and 50..=59 state no ship subtype.
    assert ShipType(70).subtype is None
    assert ShipType(9).subtype is None
    assert ShipType(79).subtype is None
    assert ShipType(30).subtype is None
    assert ShipType(52).subtype is None


def test_ship_type_reserved_code_keeps_the_ship_category_of_its_group() -> None:
    reserved_tanker = ShipType(87)
    assert reserved_tanker.code == 87
    assert reserved_tanker.category == ShipCategory.TANKER
    assert reserved_tanker.hazard is None
    assert reserved_tanker.subtype is None

    assert ShipType(8).category == ShipCategory.SPECIAL_PURPOSE
    assert ShipType(8).subtype is None
    assert ShipType(10).category == ShipCategory.SUPPORT
    assert ShipType(10).subtype is None


def test_ship_type_eq_hash_repr_int() -> None:
    assert ShipType(70) == ShipType(70)
    assert ShipType(70) != ShipType(79)
    assert hash(ShipType(70)) == hash(ShipType(70))
    assert repr(ShipType(70)) == "ShipType(70)"
    assert int(ShipType(70)) == 70
    # Not an int-backed enum: a ship type is never equal to its code.
    assert ShipType(70) != 70


def test_every_code_of_the_table_is_a_ship_type() -> None:
    for code in range(1, 100):
        ship_type = ShipType(code)
        assert ship_type.code == code
        # Each read converts a Rust enum to its binding class, and
        # raises for a variant that has no member here.
        assert isinstance(ship_type.category, ShipCategory)
        assert ship_type.hazard is None or ship_type.subtype is None


def test_every_ship_category_is_the_category_of_its_lowest_code() -> None:
    members = [m for m in vars(ShipCategory).values() if isinstance(m, ShipCategory)]
    assert len(members) == 27
    for member in members:
        assert ShipType(int(member)).category == member


def test_every_ship_subtype_is_the_subtype_of_its_code() -> None:
    members = [m for m in vars(ShipSubtype).values() if isinstance(m, ShipSubtype)]
    assert len(members) == 24
    for member in members:
        assert ShipType(int(member)).subtype == member


# 256 and -1 do not fit the field's eight bits; they are refused as any
# other code outside the table is.
@pytest.mark.parametrize("code", [0, 100, 255, 256, -1])
def test_ship_type_rejects_a_code_outside_the_table(code: int) -> None:
    with pytest.raises(ValueError, match=rf"^{code} is not a ship type"):
        ShipType(code)


def test_ship_type_field_rejects_a_bare_int() -> None:
    with pytest.raises(TypeError, match="'int' object is not an instance of 'ShipType'"):
        StaticAndVoyageA(ship_type=70)  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="'int' object is not an instance of 'ShipType'"):
        ExtendedPositionReportB(ship_type=70)  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="'int' object is not an instance of 'ShipType'"):
        StaticDataB24B(ship_type=70)  # type: ignore[arg-type]


def test_ship_type_field_accepts_a_field_state() -> None:
    value = StaticDataB24B(ship_type=FieldState.Value(ShipType(70)))
    assert value.ship_type == FieldState.Value(ShipType(70))

    invalid = StaticDataB24B(ship_type=FieldState.Invalid(100))
    assert invalid.ship_type == FieldState.Invalid(100)


def test_ship_type_code_outside_the_table_decodes_to_invalid() -> None:
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE24B_SHIP_TYPE_100)
    msgs = list(p)
    assert len(msgs) == 1
    body = msgs[0].body
    assert isinstance(body, StaticDataB24B)
    assert body.ship_type == FieldState.Invalid(100)


def test_static_and_voyage_a_shape() -> None:
    s = StaticAndVoyageA(
        mmsi=123456789,
        ais_version=AisVersion.ITU1371V5,
        imo_number=9074729,
        call_sign="ABCD",
        vessel_name="MY VESSEL",
        ship_type=ShipType(70),  # cargo
        dimensions=Dimensions(to_bow_m=100, to_stern_m=20, to_port_m=10, to_starboard_m=10),
        epfd=EpfdType.GPS,
        eta=Eta(month=6, day=15, hour=14, minute=30),
        draught_m=FieldState.AtLeast(25.5),
        destination="HAMBURG",
        dte=False,
    )
    assert s.mmsi == 123456789
    assert s.ais_version == AisVersion.ITU1371V5
    assert s.imo_number == FieldState.Value(9074729)
    assert s.call_sign == FieldState.Value("ABCD")
    assert s.vessel_name == FieldState.Value("MY VESSEL")
    assert s.ship_type == FieldState.Value(ShipType(70))
    assert s.dimensions.to_bow_m == FieldState.Value(100)
    assert s.epfd == FieldState.Value(EpfdType.GPS)
    assert s.eta.month == FieldState.Value(6)
    assert s.draught_m == FieldState.AtLeast(25.5)
    assert s.destination == FieldState.Value("HAMBURG")
    assert s.dte == FieldState.Value(False)


def test_static_and_voyage_a_all_defaults() -> None:
    s = StaticAndVoyageA()
    # A plain keyword defaults to its wire code 0.
    assert s.ais_version == AisVersion.ITU1371V1
    assert s.imo_number == FieldState.NotAvailable()
    assert s.vessel_name == FieldState.NotAvailable()
    assert s.ship_type == FieldState.NotAvailable()
    assert s.dimensions == Dimensions()
    assert s.epfd == FieldState.NotAvailable()
    assert s.eta == Eta()
    assert s.dte == FieldState.NotAvailable()


def test_sar_aircraft_position_report_shape() -> None:
    p = SarAircraftPositionReport(
        mmsi=111222333,
        altitude_m=FieldState.AtLeast(4094),
        speed_over_ground_kn=120,
        latitude_deg=58.1,
        longitude_deg=-6.2,
        altitude_sensor=AltitudeSensor.BAROMETRIC,
        dte=True,
    )
    assert p.mmsi == 111222333
    assert p.altitude_m == FieldState.AtLeast(4094)
    assert p.speed_over_ground_kn == FieldState.Value(120)
    assert p.latitude_deg.value == pytest.approx(58.1)
    assert p.longitude_deg.value == pytest.approx(-6.2)
    assert p.altitude_sensor == AltitudeSensor.BAROMETRIC
    assert p.dte is True
    # Defaults fire for unset fields:
    assert p.position_accuracy is False
    assert p.course_over_ground_deg == FieldState.NotAvailable()
    assert p.timestamp == FieldState.NotAvailable()
    assert p.assigned_flag is False
    assert p.raim is False
    assert p.radio_status == 0
    # No heading, rate of turn or navigational status exists on Type 9.
    assert not hasattr(p, "true_heading_deg")
    assert not hasattr(p, "rate_of_turn")
    assert not hasattr(p, "navigation_status")


def test_position_report_b_shape() -> None:
    p = PositionReportB(
        mmsi=222333444,
        latitude_deg=48.5,
        speed_over_ground_kn=5.0,
        class_b_cs_flag=True,
        class_b_message22_flag=True,
    )
    assert p.mmsi == 222333444
    assert p.latitude_deg.value == pytest.approx(48.5)
    assert p.speed_over_ground_kn.value == pytest.approx(5.0)
    assert p.class_b_cs_flag is True
    assert p.class_b_message22_flag is True
    # Defaults:
    assert p.timestamp == FieldState.NotAvailable()
    assert p.class_b_display_flag is False
    assert p.class_b_dsc_flag is False
    assert p.class_b_band_flag is False
    assert p.radio_status == 0
    assert p.transmit_power == TransmitPower.HIGH
    assert PositionReportB(transmit_power=TransmitPower.LOW).transmit_power == TransmitPower.LOW


def test_extended_position_report_b_shape() -> None:
    p = ExtendedPositionReportB(
        mmsi=222333444,
        vessel_name="CLASS B",
        ship_type=ShipType(37),
        dimensions=Dimensions(to_bow_m=15),
        epfd=EpfdType.GLONASS,
    )
    assert p.mmsi == 222333444
    assert p.vessel_name == FieldState.Value("CLASS B")
    assert p.ship_type == FieldState.Value(ShipType(37))
    assert p.dimensions.to_bow_m == FieldState.Value(15)
    assert p.epfd == FieldState.Value(EpfdType.GLONASS)
    assert p.timestamp == FieldState.NotAvailable()
    assert p.dte is False
    assert p.assigned_flag is False


def test_aid_to_navigation_report_shape() -> None:
    p = AidToNavigationReport(
        mmsi=992471234,
        aton_type=AtonType.PORT_HAND_MARK,
        name="RED BUOY 7",
        latitude_deg=-4.8,
        longitude_deg=11.0,
        dimensions=Dimensions(to_bow_m=3, to_stern_m=4, to_port_m=1, to_starboard_m=2),
        epfd=EpfdType.GPS,
        timestamp=Timestamp.Second(42),
        off_position=True,
        aton_status=0xA5,
        virtual_aton=True,
    )
    assert p.mmsi == 992471234
    assert p.aton_type == AtonType.PORT_HAND_MARK
    assert p.name == FieldState.Value("RED BUOY 7")
    assert p.label == FieldState.NotAvailable()
    assert AidToNavigationReport(label="LB1").label == FieldState.Value("LB1")
    assert p.latitude_deg.value == pytest.approx(-4.8)
    assert p.longitude_deg.value == pytest.approx(11.0)
    assert p.dimensions.to_bow_m == FieldState.Value(3)
    assert p.dimensions.to_starboard_m == FieldState.Value(2)
    assert p.epfd == FieldState.Value(EpfdType.GPS)
    assert p.timestamp == FieldState.Value(Timestamp.Second(42))
    assert p.off_position is True
    assert p.aton_status == 0xA5
    assert p.virtual_aton is True
    # Defaults fire for unset fields:
    assert p.position_accuracy is False
    assert p.raim is False
    assert p.assigned_flag is False
    # No speed, course or heading exists on Type 21.
    assert not hasattr(p, "speed_over_ground_kn")
    assert not hasattr(p, "course_over_ground_deg")
    assert not hasattr(p, "true_heading_deg")


def test_aid_to_navigation_report_all_defaults() -> None:
    p = AidToNavigationReport()
    assert p.mmsi == 0
    assert p.aton_type == AtonType.NOT_SPECIFIED
    assert p.name == FieldState.NotAvailable()
    assert p.label == FieldState.NotAvailable()
    assert p.dimensions == Dimensions()
    assert p.epfd == FieldState.NotAvailable()
    assert p.timestamp == FieldState.NotAvailable()
    assert p.aton_status == 0


def test_static_data_b24a_shape() -> None:
    s = StaticDataB24A(mmsi=222333444, vessel_name="NAMED")
    assert s.mmsi == 222333444
    assert s.vessel_name == FieldState.Value("NAMED")
    assert StaticDataB24A().vessel_name == FieldState.NotAvailable()


def test_static_data_b24a_repr_names_each_value_by_its_property() -> None:
    s = StaticDataB24A(mmsi=1, vessel_name="EVER GIVEN")
    assert repr(s) == "StaticDataB24A(mmsi=1, vessel_name=FieldState.Value('EVER GIVEN'))"


def test_static_data_b24b_shape() -> None:
    s = StaticDataB24B(
        mmsi=222333444,
        ship_type=ShipType(37),
        vendor_id="VND1",
        manufacturer_id=ManufacturerId(mnemonic_code="VND", unit_model_code=12),
        call_sign="CS1",
        extent=Type24BExtent.Dimensions(Dimensions(to_bow_m=12)),
        epfd=EpfdType.GALILEO,
    )
    assert s.mmsi == 222333444
    assert s.ship_type == FieldState.Value(ShipType(37))
    assert s.vendor_id == FieldState.Value("VND1")
    assert s.manufacturer_id == ManufacturerId(mnemonic_code="VND", unit_model_code=12)
    assert s.call_sign == FieldState.Value("CS1")
    assert isinstance(s.extent, Type24BExtent.Dimensions)
    assert s.extent.dimensions.to_bow_m == FieldState.Value(12)
    assert s.epfd == FieldState.Value(EpfdType.GALILEO)
    assert s.vdes_capabilities == VdesCapabilities.AIS_ONLY
    assert (
        StaticDataB24B(vdes_capabilities=VdesCapabilities.ASM_VDE_TER).vdes_capabilities
        == VdesCapabilities.ASM_VDE_TER
    )
    assert not hasattr(s, "dimensions")
    assert not hasattr(s, "mothership_mmsi")


def test_static_data_b24b_takes_manufacturer_id_beside_vendor_id() -> None:
    manufacturer_id = ManufacturerId(mnemonic_code="SMT")
    s = StaticDataB24B(
        mmsi=1,
        ship_type=ShipType(37),
        vendor_id="SMT",
        manufacturer_id=manufacturer_id,
        call_sign="CS1",
    )
    assert s.vendor_id == FieldState.Value("SMT")
    assert s.manufacturer_id == manufacturer_id
    assert s.call_sign == FieldState.Value("CS1")


def test_static_data_b24b_defaults() -> None:
    # The extent defaults to dimensions with every member not available,
    # as a Rust message always carries one of the two variants.
    s = StaticDataB24B()
    assert s.extent == Type24BExtent.Dimensions(Dimensions())
    assert s.vendor_id == FieldState.NotAvailable()
    assert s.manufacturer_id == ManufacturerId()
    assert s.ship_type == FieldState.NotAvailable()
    assert s.epfd == FieldState.NotAvailable()


def test_other_shape() -> None:
    # Type 8 (binary broadcast) is not decoded, so it is a realistic Other.
    o = Other(msg_type=8, raw_payload=b"\x01\x02\x03", total_bits=24)
    assert o.msg_type == 8
    assert o.raw_payload == b"\x01\x02\x03"
    assert o.total_bits == 24


def test_ais_message_class_exists() -> None:
    assert AisMessage.__name__ == "AisMessage"


def test_ais_message_construct_type1() -> None:
    body = PositionReportA(mmsi=123456789, latitude_deg=48.5)
    msg = AisMessage(is_own_ship=False, type_tag="type1", body=body)
    assert msg.is_own_ship is False
    assert msg.type_tag == "type1"
    # body getter returns a reference to the same body instance (Py<PyAny>
    # clone_ref bumps refcount, does not deep-copy).
    assert msg.body is body


def test_ais_message_construct_own_ship() -> None:
    body = StaticDataB24A(mmsi=222333444, vessel_name="OWN")
    msg = AisMessage(is_own_ship=True, type_tag="type24a", body=body)
    assert msg.is_own_ship is True
    assert msg.type_tag == "type24a"
    assert isinstance(msg.body, StaticDataB24A)
    assert msg.body.vessel_name == FieldState.Value("OWN")


def test_ais_message_body_with_other_variant() -> None:
    body = Other(msg_type=8, raw_payload=b"\x01\x02", total_bits=16)
    msg = AisMessage(is_own_ship=False, type_tag="other", body=body)
    assert msg.type_tag == "other"
    assert isinstance(msg.body, Other)
    assert msg.body.msg_type == 8


# Each type tag with a body of the class a parser yields under it.
BODY_OF_TYPE_TAG: dict[TypeTag, AisMessageBody] = {
    "type1": PositionReportA(mmsi=1),
    "type2": PositionReportA(mmsi=2),
    "type3": PositionReportA(mmsi=3),
    "type4": BaseStationReport(mmsi=4),
    "type11": BaseStationReport(mmsi=11),
    "type5": StaticAndVoyageA(mmsi=5),
    "type9": SarAircraftPositionReport(mmsi=9),
    "type18": PositionReportB(mmsi=18),
    "type19": ExtendedPositionReportB(mmsi=19),
    "type27": LongRangePositionReport(mmsi=27),
    "type21": AidToNavigationReport(mmsi=21),
    "type24a": StaticDataB24A(mmsi=24),
    "type24b": StaticDataB24B(mmsi=24),
    "other": Other(msg_type=8, raw_payload=b"\x01\x02", total_bits=16),
}


# Each type tag with the sentences of one message a parser yields under
# it. Type 8 is a message type that is not decoded, which yields `"other"`.
SENTENCES_OF_TYPE_TAG: dict[TypeTag, bytes] = {
    "type1": AIVDM_TYPE1,
    "type2": AIVDM_TYPE2_GPSD,
    "type3": AIVDM_TYPE3_GPSD,
    "type4": AIVDM_TYPE4,
    "type11": AIVDM_TYPE11,
    "type5": AIVDM_TYPE5_FRAG1 + AIVDM_TYPE5_FRAG2,
    "type9": AIVDM_TYPE9_GPSD_T9_2,
    "type18": AIVDM_TYPE18_LOW_POWER,
    "type19": AIVDM_TYPE19_GPSD,
    "type21": AIVDM_TYPE21_LABEL,
    "type24a": AIVDM_TYPE24A_GPSD,
    "type24b": AIVDM_TYPE24B_MANUFACTURER_ID,
    "type27": AIVDM_TYPE27,
    "other": AIVDM_TYPE8,
}


def test_the_type_tag_tables_have_a_row_for_each_type_tag() -> None:
    assert set(BODY_OF_TYPE_TAG) == set(get_args(TypeTag))
    assert set(SENTENCES_OF_TYPE_TAG) == set(get_args(TypeTag))


def test_the_body_table_has_a_body_of_each_body_class() -> None:
    classes = {type(body) for body in BODY_OF_TYPE_TAG.values()}

    assert classes == set(get_args(AisMessageBody))


@pytest.mark.parametrize("type_tag", get_args(TypeTag))
def test_a_decoded_message_has_its_type_tag_and_a_body_of_its_class(
    type_tag: TypeTag,
) -> None:
    """The bindings choose the type tag of a decoded message from the
    kind of body the decoder returns. This holds each choice, and that
    `BODY_OF_TYPE_TAG` pairs each type tag with the class a parser
    yields under it."""
    p = AisParser.streaming()
    p.feed(SENTENCES_OF_TYPE_TAG[type_tag])
    msg = p.next_message()

    assert msg is not None
    assert msg.type_tag == type_tag
    assert type(msg.body) is type(BODY_OF_TYPE_TAG[type_tag])


@pytest.mark.parametrize("type_tag", get_args(TypeTag))
def test_ais_message_takes_each_type_tag(type_tag: TypeTag) -> None:
    # The two annotations are checked too: mypy and pyright fail this
    # when the stub types the `type_tag` argument as anything narrower
    # than the alias, or the property as anything wider.
    msg = AisMessage(
        is_own_ship=False, type_tag=type_tag, body=BODY_OF_TYPE_TAG[type_tag]
    )
    read_back: TypeTag = msg.type_tag

    assert read_back == type_tag


@pytest.mark.parametrize("type_tag", ["type6", "Type1", ""])
def test_ais_message_raises_for_a_string_that_is_no_type_tag(type_tag: str) -> None:
    """The message lists every type tag the bindings have: one list in
    their source declares the type tags a parser returns and the strings
    the constructor takes. So this holds `TypeTag` to the bindings in
    both directions: a string that either side gains or drops changes the
    text."""
    accepted = ", ".join(f"'{member}'" for member in get_args(TypeTag))
    message = re.escape(f'type_tag must be one of {accepted}, got "{type_tag}"')

    # The `type: ignore` is checked too: mypy reports it as unused when
    # the stub types `type_tag` wide enough to take a `str`.
    body = PositionReportA(mmsi=1)
    with pytest.raises(ValueError, match=f"^{message}$"):
        AisMessage(is_own_ship=False, type_tag=type_tag, body=body)  # type: ignore[arg-type]


def _type_tags_of(body: AisMessageBody) -> list[TypeTag]:
    """The type tags `BODY_OF_TYPE_TAG` has over a message body of the
    class of `body`."""
    return [
        type_tag
        for type_tag, row in BODY_OF_TYPE_TAG.items()
        if type(row) is type(body)
    ]


# Each type tag over one body of each body class that does not take it.
MISMATCHED_PAIRS: list[tuple[TypeTag, AisMessageBody]] = [
    (type_tag, body)
    for body in {type(row): row for row in BODY_OF_TYPE_TAG.values()}.values()
    for type_tag in get_args(TypeTag)
    if type_tag not in _type_tags_of(body)
]


@pytest.mark.parametrize(
    ("type_tag", "body"),
    MISMATCHED_PAIRS,
    ids=[f"{tag}-over-{type(body).__name__}" for tag, body in MISMATCHED_PAIRS],
)
def test_ais_message_raises_for_a_type_tag_the_body_class_does_not_take(
    type_tag: TypeTag, body: AisMessageBody
) -> None:
    """`BODY_OF_TYPE_TAG` gives the type tags the class of a message body
    takes, and a parser test holds that table to what decoding yields.
    So this holds the constructor to the parser: with
    `test_ais_message_takes_each_type_tag`, a type tag over a body class
    raises exactly when no parser yields the two together."""
    wanted = [f"'{tag}'" for tag in _type_tags_of(body)]
    listed = wanted[0] if len(wanted) == 1 else "one of " + ", ".join(wanted)
    message = re.escape(
        f"type_tag must be {listed} for body class {type(body).__name__}, "
        f'got "{type_tag}"'
    )

    with pytest.raises(ValueError, match=f"^{message}$"):
        AisMessage(is_own_ship=False, type_tag=type_tag, body=body)


@pytest.mark.parametrize(
    ("body", "class_name"),
    [
        ("junk", "str"),
        (None, "NoneType"),
        (5, "int"),
        ([1, 2], "list"),
        (NavStatus.AT_ANCHOR, "marlin.ais.NavStatus"),
        (Hdt(talker=b"IN", heading_true_deg=1.0), "marlin.nmea.Hdt"),
        (to_dataclass(PositionReportA(mmsi=1)), "marlin.dataclasses.PositionReportA"),
        (PositionReportA, "type"),
    ],
    ids=[
        "str",
        "none",
        "int",
        "list",
        "enum-member",
        "nmea-message",
        "dataclass-mirror-of-a-body",
        "body-class-itself",
    ],
)
def test_ais_message_raises_for_a_body_that_is_no_instance_of_a_body_class(
    body: object, class_name: str
) -> None:
    """The message lists every body class the constructor takes, so this
    holds `AisMessageBody` to the bindings in both directions: a class
    that either side gains or drops changes the text."""
    accepted = ", ".join(cls.__name__ for cls in get_args(AisMessageBody))
    message = re.escape(f"body must be one of {accepted}, got {class_name}")

    with pytest.raises(TypeError, match=f"^{message}$"):
        AisMessage(is_own_ship=False, type_tag="type1", body=body)  # type: ignore[arg-type]


def test_ais_message_checks_the_body_before_the_type_tag() -> None:
    with pytest.raises(TypeError, match="^body must be one of "):
        AisMessage(is_own_ship=False, type_tag="type4", body="junk")  # type: ignore[arg-type]


def test_ais_message_repr() -> None:
    msg = AisMessage(
        is_own_ship=True,
        type_tag="type24a",
        body=StaticDataB24A(mmsi=1),
    )
    # The whole text: the body is printed in full, and each value as Python
    # prints it (`True`, `'type24a'`).
    assert repr(msg) == (
        "AisMessage(is_own_ship=True, type_tag='type24a', "
        "body=StaticDataB24A(mmsi=1, vessel_name=FieldState.NotAvailable()), "
        "repeat_indicator=0, corrections=())"
    )


def test_ais_message_repeat_indicator_defaults_to_zero() -> None:
    msg = AisMessage(is_own_ship=False, type_tag="type1", body=PositionReportA(mmsi=1))
    assert msg.repeat_indicator == 0


def test_ais_message_repeat_indicator_from_the_constructor() -> None:
    msg = AisMessage(
        is_own_ship=False,
        type_tag="type1",
        body=PositionReportA(mmsi=1),
        repeat_indicator=3,
    )
    assert msg.repeat_indicator == 3


def test_ais_message_repeat_indicator_from_the_parser() -> None:
    p = AisParser.one_shot()
    p.feed(AIVDM_TYPE1_REPEAT_INDICATOR_2)
    msg = p.next_message()
    assert msg is not None
    assert msg.type_tag == "type1"
    assert msg.repeat_indicator == 2
    mirror = to_dataclass(msg)
    assert isinstance(mirror, AisMessageMirror)
    assert mirror.repeat_indicator == 2


def test_one_shot_parser_decodes_a_sentence_after_two_tag_blocks() -> None:
    p = AisParser.one_shot()
    p.feed(
        tag_block(b"c:1577836800")
        + tag_block(b"s:relay")
        + AIVDM_TYPE1_REPEAT_INDICATOR_2
    )
    msg = p.next_message()
    assert msg is not None
    assert msg.type_tag == "type1"


# ---------- BitReader ----------


def test_bit_reader_basic() -> None:
    # 0b10101010 0b11110000 → first bit 1, next 7 bits 0101010, then 8 remain.
    data = bytes([0b10101010, 0b11110000])
    reader = BitReader(data, total_bits=16)
    assert reader.u(1) == 1
    assert reader.u(7) == 0b0101010
    assert reader.remaining() == 8


def test_bit_reader_signed() -> None:
    # Upper 6 bits of 0b11111100 = 0b111111 = -1 in 6-bit two's complement.
    data = bytes([0b11111100])
    reader = BitReader(data, total_bits=6)
    assert reader.i(6) == -1


def test_bit_reader_past_end() -> None:
    # Total bits 4, buffer has 8; read past the declared end saturates to 0.
    reader = BitReader(bytes([0xFF]), total_bits=4)
    assert reader.u(4) == 0b1111
    assert reader.u(4) == 0  # past-end → 0
    assert reader.remaining() == 0


def test_bit_reader_bool() -> None:
    # 0b10000000: first bit True, next bit False.
    reader = BitReader(bytes([0b10000000]), total_bits=8)
    assert reader.b() is True
    assert reader.b() is False


def test_bit_reader_string_6bit() -> None:
    # "AB" as two 6-bit AIS chars = 000001 000010, packed into bytes.
    # 000001 000010 00xxxx xxxxxxxx (padding) = 0b00000100 0b00100000
    reader = BitReader(bytes([0b00000100, 0b00100000]), total_bits=12)
    assert reader.string(2) == "AB"


def test_bit_reader_string_preserves_at_padding() -> None:
    # Upstream marlin_ais::BitReader::string does NOT trim trailing '@'
    # (which is AIS 6-bit code 0). The typed message decoders (e.g.
    # StaticAndVoyageA.vessel_name) are the layer that trims. This test
    # pins the primitive's raw-preservation behaviour.
    # "A@@@" = 000001 000000 000000 000000 = 24 bits packed big-endian.
    reader = BitReader(bytes([0b00000100, 0b00000000, 0b00000000]), total_bits=24)
    assert reader.string(4) == "A@@@"


def test_bit_reader_string_stops_at_the_end_of_the_payload() -> None:
    # 12 bits hold "AB". Four characters are asked for and two start
    # before the end; the cursor still advances by 4 × 6 bits.
    reader = BitReader(bytes([0b00000100, 0b00100000]), total_bits=12)
    assert reader.string(4) == "AB"
    assert repr(reader) == "BitReader(total_bits=12, cursor=24, remaining=0)"
    assert reader.u(6) == 0


def test_bit_reader_string_with_a_huge_count_allocates_for_the_payload() -> None:
    # A count far past the payload once asked the allocator for that many
    # bytes, which ended the interpreter: no `except` catches an abort.
    assert BitReader(b"", total_bits=0).string(10**15) == ""
    # The declared length does not stand in for bytes that are not there.
    assert BitReader(b"", total_bits=10**15).string(10**15) == ""


def test_bit_reader_read_across_byte_boundary() -> None:
    # Two bytes 0xAB 0xCD = 1010 1011 1100 1101. Read 4 bits, then 12
    # bits (spans the byte boundary: last 4 bits of byte 0 + all of byte 1).
    reader = BitReader(bytes([0xAB, 0xCD]), total_bits=16)
    assert reader.u(4) == 0xA       # 1010
    assert reader.u(12) == 0xBCD    # 1011 1100 1101
    assert reader.remaining() == 0


def test_bit_reader_unsigned_read_above_64_bits_raises_and_reads_nothing() -> None:
    # 104 bits: the bytes 0x01 to 0x0D. A read returns 64 bits at most,
    # so a wider one once returned the first 64 and moved the cursor by
    # the width asked for, past bits that nothing had read.
    reader = BitReader(bytes(range(1, 14)), total_bits=104)
    with pytest.raises(ValueError, match=r"^n must be at most 64, got 65$"):
        reader.u(65)
    assert repr(reader) == "BitReader(total_bits=104, cursor=0, remaining=104)"
    assert reader.u(64) == 0x0102_0304_0506_0708


def test_bit_reader_signed_read_above_64_bits_raises_and_reads_nothing() -> None:
    # 72 bits: the sign bit, then zeros.
    reader = BitReader(bytes([0x80, 0, 0, 0, 0, 0, 0, 0, 0]), total_bits=72)
    with pytest.raises(ValueError, match=r"^n must be at most 64, got 65$"):
        reader.i(65)
    assert repr(reader) == "BitReader(total_bits=72, cursor=0, remaining=72)"
    assert reader.i(64) == -(2**63)


def test_bit_reader_reads_64_bits() -> None:
    # 64 is the widest read: it is not the first width that raises.
    data = bytes([0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF])
    assert BitReader(data, total_bits=64).u(64) == 0x0123_4567_89AB_CDEF
    assert BitReader(bytes([0xFF] * 8), total_bits=64).i(64) == -1


def test_bit_reader_reads_a_field_above_64_bits_in_parts() -> None:
    # 104 bits, the bytes 0x01 to 0x0D, as 64 and 40: every bit is read.
    reader = BitReader(bytes(range(1, 14)), total_bits=104)
    assert reader.u(64) == 0x0102_0304_0506_0708
    assert reader.u(40) == 0x09_0A0B_0C0D
    assert reader.remaining() == 0


def test_bit_reader_reads_the_body_of_a_message_type_that_is_not_decoded() -> None:
    # The reads of the `BitReader` example in GUIDE.md, on a Type 8. When
    # Type 8 gets a body class, this test and that example move to a
    # message type that still arrives as `Other`.
    parser = AisParser.streaming()
    parser.feed(AIVDM_TYPE8)
    body = list(parser)[0].body
    assert isinstance(body, Other)
    assert body.msg_type == 8
    assert body.total_bits == 96

    reader = BitReader(body.raw_payload, body.total_bits)
    reader.skip(6)  # message type: the payload starts with it
    reader.skip(2)  # repeat indicator
    assert reader.position() == 8
    assert reader.u(30) == 366999712  # MMSI
    reader.skip(2)  # spare
    assert reader.u(10) == 1  # designated area code
    assert reader.u(6) == 31  # function identifier
    assert reader.remaining() == 96 - 56


def test_bit_reader_reads_zeros_past_the_end_of_a_short_other_body() -> None:
    # The first seven characters of the Type 8 sample with four fill
    # bits: 38 bits, which end after the MMSI. `total_bits` is neither
    # the 40 bits of the five bytes nor the 42 bits of the characters.
    parser = AisParser.streaming()
    parser.feed(aivdm(1, 1, None, "A", b"85Mwp`0", 4))
    body = list(parser)[0].body
    assert isinstance(body, Other)
    assert body.msg_type == 8
    assert body.total_bits == 38
    assert len(body.raw_payload) == 5

    reader = BitReader(body.raw_payload, body.total_bits)
    assert reader.u(6) == 8  # message type
    assert reader.u(2) == 0  # repeat indicator
    assert reader.u(30) == 366999712  # MMSI
    assert reader.remaining() == 0
    assert reader.u(14) == 0  # DAC and more: past the end
    assert reader.i(28) == 0
    assert reader.b() is False


def test_bit_reader_zero_width_read_returns_zero_and_does_not_advance() -> None:
    # The limit on a width is 64 from above; nothing bounds it from below.
    reader = BitReader(bytes([0xFF]), total_bits=8)
    assert reader.u(0) == 0
    assert reader.i(0) == 0
    assert repr(reader) == "BitReader(total_bits=8, cursor=0, remaining=8)"


def test_bit_reader_width_that_no_machine_word_holds_raises_overflow_error() -> None:
    # The conversion of the argument raises it, as for every unsigned
    # argument of the bindings, before the check on the width runs.
    reader = BitReader(bytes([0xFF]), total_bits=8)
    with pytest.raises(OverflowError):
        reader.u(-1)
    with pytest.raises(OverflowError):
        reader.i(2**70)
    assert repr(reader) == "BitReader(total_bits=8, cursor=0, remaining=8)"


def test_bit_reader_reads_64_bits_past_the_end_as_zero() -> None:
    # The widest read with no bit before the end, on a payload of no
    # bits and on one that the cursor has passed.
    assert BitReader(b"", total_bits=0).u(64) == 0
    assert BitReader(b"", total_bits=0).i(64) == 0
    reader = BitReader(bytes([0xFF, 0xFF]), total_bits=8)
    assert reader.u(8) == 0xFF
    assert reader.u(64) == 0
    assert reader.i(64) == 0


def test_bit_reader_skip_moves_the_cursor_and_reads_nothing() -> None:
    # 0001_0010 0011_0100 0101_0110. Twelve bits are skipped, across the
    # first byte boundary, and the next eight are 0100_0101.
    reader = BitReader(bytes([0x12, 0x34, 0x56]), total_bits=24)
    reader.skip(12)
    assert reader.position() == 12
    assert reader.remaining() == 12
    assert reader.u(8) == 0x45


def test_bit_reader_skip_takes_a_count_above_64_bits() -> None:
    # 104 bits, zeros but for the last four, 1010. `u(100)` raises
    # `ValueError`; a skip of 100 leaves those four.
    reader = BitReader(bytes([0] * 12 + [0x0A]), total_bits=104)
    reader.skip(100)
    assert reader.position() == 100
    assert reader.remaining() == 4
    assert reader.u(4) == 0b1010


def test_bit_reader_skip_past_the_end_raises_nothing() -> None:
    # The payload has 16 bits and 8 are declared, so the bits a read
    # must not return are ones.
    reader = BitReader(bytes([0xFF, 0xFF]), total_bits=8)
    reader.skip(12)
    assert repr(reader) == "BitReader(total_bits=8, cursor=12, remaining=0)"
    assert reader.u(4) == 0
    assert reader.string(2) == ""


def test_bit_reader_skip_of_a_count_that_no_machine_word_holds_raises_overflow_error() -> None:
    # The conversion of the argument raises it, as for a width.
    reader = BitReader(bytes([0xFF]), total_bits=8)
    with pytest.raises(OverflowError):
        reader.skip(-1)
    with pytest.raises(OverflowError):
        reader.skip(2**70)
    assert reader.position() == 0


def test_bit_reader_position_follows_each_read() -> None:
    # 24 bits; the position does not depend on what they hold.
    reader = BitReader(bytes([0x04, 0x25, 0x20]), total_bits=24)
    assert reader.position() == 0
    reader.u(3)
    assert reader.position() == 3
    reader.i(5)
    assert reader.position() == 8
    reader.b()
    assert reader.position() == 9
    reader.string(1)
    assert reader.position() == 15


def test_bit_reader_position_can_be_above_total_bits() -> None:
    # 12 bits hold "AB". A string of four characters moves the cursor
    # by 4 × 6 bits, and a read past the end moves it by its width.
    reader = BitReader(bytes([0b00000100, 0b00100000]), total_bits=12)
    assert reader.string(4) == "AB"
    assert reader.position() == 24
    assert reader.u(6) == 0
    assert reader.position() == 30
    assert reader.remaining() == 0


def test_bit_reader_remaining_counts_to_a_total_bits_above_the_payload() -> None:
    # 100 bits are declared over 8. `remaining()` counts to the declared
    # length, and a read past the 8 bits returns zeros before it is 0.
    reader = BitReader(bytes([0xFF]), total_bits=100)
    assert reader.remaining() == 100
    reader.skip(50)
    assert reader.remaining() == 50
    assert reader.u(8) == 0
    assert reader.string(2) == ""
    assert repr(reader) == "BitReader(total_bits=100, cursor=70, remaining=30)"
    reader.skip(31)
    assert reader.remaining() == 0


def test_bit_reader_read_after_a_cursor_far_past_the_end_returns() -> None:
    # A read once walked from the start of the payload to the cursor,
    # 64 bits a step. This string puts the cursor at the largest machine
    # word, where one such read takes more than a year. The suite has no
    # timeout, so a read that walks again shows as a test that hangs.
    reader = BitReader(b"", total_bits=0)
    assert reader.string(sys.maxsize) == ""
    assert reader.position() == 2 * sys.maxsize + 1
    assert reader.u(8) == 0
    assert reader.i(8) == 0
    assert reader.b() is False
    assert reader.string(1) == ""
    reader.skip(1)
    assert reader.position() == 2 * sys.maxsize + 1
    assert reader.remaining() == 0


# ---------- decoding through the parser ----------


def test_ais_streaming_single_fragment() -> None:
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE1)
    messages = list(p)
    assert len(messages) == 1
    assert isinstance(messages[0], AisMessage)
    assert isinstance(messages[0].body, PositionReportA)
    assert messages[0].type_tag == "type1"


def test_ais_classic_type1_decodes_field_states() -> None:
    # The sample Type 1 sentence: ROT -128 and heading 511 are not
    # available, the timestamp is second 40, the manoeuvre code 0 is not
    # available, navigation status 0 is a value.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE1)
    body = list(p)[0].body
    assert isinstance(body, PositionReportA)
    assert body.rate_of_turn == FieldState.NotAvailable()
    assert body.true_heading_deg == FieldState.NotAvailable()
    assert body.timestamp == FieldState.Value(Timestamp.Second(40))
    assert body.special_manoeuvre == FieldState.NotAvailable()
    assert body.navigation_status == FieldState.Value(NavStatus.UNDERWAY)
    assert body.speed_over_ground_kn == FieldState.Value(0.0)
    assert body.latitude_deg.value == pytest.approx(51.229637, abs=1e-6)


def test_a_decoded_tenth_equals_its_decimal() -> None:
    # The sample sentence carries a course of 1107 tenths of a degree. No
    # binary float is 110.7; the field holds the double nearest it, which
    # is the one Python writes as 110.7.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE1)
    body = list(p)[0].body
    assert isinstance(body, PositionReportA)
    assert body.course_over_ground_deg == FieldState.Value(110.7)
    assert repr(body.course_over_ground_deg) == "FieldState.Value(110.7)"


def test_a_constructor_keeps_the_double_it_is_given() -> None:
    # 0.1 + 0.2 is not the double 0.3, and 1e39 is beyond a 32-bit float:
    # the field holds each as given.
    built = PositionReportA(speed_over_ground_kn=0.1 + 0.2, course_over_ground_deg=1e39)
    assert built.speed_over_ground_kn.value == 0.1 + 0.2
    assert built.course_over_ground_deg.value == 1e39
    assert built != PositionReportA(speed_over_ground_kn=0.3, course_over_ground_deg=1e39)
    assert RateOfTurn.DegPerMin(19.7).deg_per_min == 19.7


@pytest.mark.parametrize(
    ("sentence", "expected"),
    [
        (AIVDM_TYPE1_ROT_PLUS_127, TurnDirection.RIGHT),
        (AIVDM_TYPE1_ROT_MINUS_127, TurnDirection.LEFT),
    ],
    ids=["plus_127_right", "minus_127_left"],
)
def test_position_report_a_rate_of_turn_no_indicator(
    sentence: bytes, expected: TurnDirection
) -> None:
    # Raw ROT ±127 is the "turning faster than 5°/30 s, no turn indicator"
    # status: a value of the field's own sum type, not a field state and
    # not a fabricated ±720 °/min.
    p = AisParser.streaming()
    p.feed(sentence)
    msgs = list(p)
    assert len(msgs) == 1
    body = msgs[0].body
    assert isinstance(body, PositionReportA)
    assert body.mmsi == 123456789
    assert body.rate_of_turn == FieldState.Value(RateOfTurn.NoIndicator(expected))
    match body.rate_of_turn:
        case FieldState.Value(RateOfTurn.NoIndicator(direction)):
            assert direction == expected
        case other:
            pytest.fail(f"unexpected rate of turn {other!r}")


def test_position_report_a_invalid_and_over_range_states() -> None:
    # Navigation status 9 and manoeuvre 3 are reserved, longitude +181°
    # + 1 and latitude +91° + 1 lie beyond the defined range by a code
    # other than not available, COG 3601 and heading 360 are undefined:
    # each is FieldState.Invalid with the wire integer. SOG 1022 is the
    # over-range bound and timestamp 61 the manual-input status.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE1_INVALID_AND_OVER_RANGE)
    body = list(p)[0].body
    assert isinstance(body, PositionReportA)
    assert body.navigation_status == FieldState.Invalid(9)
    assert isinstance(body.speed_over_ground_kn, FieldState.AtLeast)
    assert body.speed_over_ground_kn == FieldState.AtLeast(102.2)
    assert body.speed_over_ground_kn.bound == pytest.approx(102.2)
    assert body.longitude_deg == FieldState.Invalid(181 * 600_000 + 1)
    assert body.latitude_deg == FieldState.Invalid(91 * 600_000 + 1)
    assert body.course_over_ground_deg == FieldState.Invalid(3601)
    assert body.true_heading_deg == FieldState.Invalid(360)
    assert body.timestamp == FieldState.Value(
        Timestamp.PositioningStatus(PositioningStatus.MANUAL_INPUT)
    )
    assert body.special_manoeuvre == FieldState.Invalid(3)
    assert body.speed_over_ground_kn.value is None
    assert body.speed_over_ground_kn.value_or_bound == pytest.approx(102.2)


def test_position_report_a_edition_6_codes() -> None:
    # Navigational status 11 is a value, where it was invalid, and the
    # bit after the two spare bits is the transmit power.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE1_EDITION_6)
    body = list(p)[0].body
    assert isinstance(body, PositionReportA)
    assert body.mmsi == 123456789
    assert body.navigation_status == FieldState.Value(NavStatus.TOWING_ASTERN)
    assert body.transmit_power == TransmitPower.LOW
    assert body.raim is False


def test_position_report_a_before_edition_6_reads_high_power() -> None:
    # A station built to an earlier edition sends zero in the spare bits.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE1)
    body = list(p)[0].body
    assert isinstance(body, PositionReportA)
    assert body.transmit_power == TransmitPower.HIGH


def test_position_report_b_low_transmit_power() -> None:
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE18_LOW_POWER)
    body = list(p)[0].body
    assert isinstance(body, PositionReportB)
    assert body.mmsi == 123456789
    assert body.transmit_power == TransmitPower.LOW
    assert body.class_b_cs_flag is False


def test_static_data_b24b_edition_6_codes() -> None:
    # EPFD 9 is BDS, where it was invalid, and the last two bits are the
    # VDES capabilities.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE24B_EDITION_6)
    body = list(p)[0].body
    assert isinstance(body, StaticDataB24B)
    assert body.mmsi == 123456789
    assert body.epfd == FieldState.Value(EpfdType.BDS)
    assert body.vdes_capabilities == VdesCapabilities.ASM_VDE_TER_VDE_SAT


def test_aid_to_navigation_report_label() -> None:
    # An extension that starts with @@@ is the label, and the name is the
    # 20-character name alone.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE21_LABEL)
    body = list(p)[0].body
    assert isinstance(body, AidToNavigationReport)
    assert body.mmsi == 992471234
    assert body.aton_type == AtonType.RACON_OR_MATON
    assert body.name == FieldState.Value("NORTH CARDINAL")
    assert body.label == FieldState.Value("LB1")


def test_static_and_voyage_a_gpsd_vector() -> None:
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE5_FRAG1 + AIVDM_TYPE5_FRAG2)
    msgs = list(p)
    assert len(msgs) == 1
    body = msgs[0].body
    assert isinstance(body, StaticAndVoyageA)
    assert body.mmsi == 369190000
    # The station's AIS version indicator is code 0.
    assert body.ais_version == AisVersion.ITU1371V1
    assert body.vessel_name == FieldState.Value("MT.MITCHELL")
    assert body.destination == FieldState.Value("SEATTLENF]ISA")
    assert isinstance(body.ship_type, FieldState.Value)
    assert body.ship_type.value.code == 99
    assert body.ship_type.value.category == ShipCategory.OTHER
    # The 424-bit payload carries the DTE bit.
    assert body.dte == FieldState.Value(True)


def test_static_data_b24b_reads_the_identification_field_both_ways() -> None:
    # One 42-bit field, two readings (ADR-0025). This station sends the
    # three fields of a manufacturer ID, so the last four characters of
    # its vendor ID are the bits of two numbers.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE24B_MANUFACTURER_ID)
    msgs = list(p)
    assert len(msgs) == 1
    body = msgs[0].body
    assert isinstance(body, StaticDataB24B)
    assert body.manufacturer_id == ManufacturerId(
        mnemonic_code="SMT", unit_model_code=1, unit_serial_number=479239
    )
    assert body.vendor_id == FieldState.Value("SMTE5@G")


def test_static_data_b24b_mothership_mmsi() -> None:
    # An auxiliary-craft MMSI (98MIDxxxx) carries the mother ship's MMSI
    # in the 30 bits that otherwise hold dimensions (ADR-0002); the extent
    # is the MothershipMmsi variant class (ADR-0009).
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE24B_AUXILIARY_CRAFT)
    msgs = list(p)
    assert len(msgs) == 1
    body = msgs[0].body
    assert isinstance(body, StaticDataB24B)
    assert body.mmsi == 987654321
    assert body.ship_type == FieldState.Value(ShipType(37))
    assert body.vendor_id == FieldState.Value("VND1234")
    assert body.manufacturer_id == ManufacturerId(
        mnemonic_code="VND", unit_model_code=12, unit_serial_number=470260
    )
    assert body.call_sign == FieldState.Value("CS001")
    assert body.extent == Type24BExtent.MothershipMmsi(211000123)
    assert body.epfd == FieldState.Value(EpfdType.GPS)


def test_sar_aircraft_position_report_gpsd_t9_2() -> None:
    # A Type 9 payload decodes to SarAircraftPositionReport with
    # type_tag "type9" instead of landing in Other. Expected values are
    # the gpsd .chk entries for T9-2; lon/lat converted to degrees.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE9_GPSD_T9_2)
    msgs = list(p)
    assert len(msgs) == 1
    assert msgs[0].type_tag == "type9"
    body = msgs[0].body
    assert isinstance(body, SarAircraftPositionReport)
    assert body.mmsi == 111232511
    assert body.altitude_m == FieldState.Value(303)
    assert body.speed_over_ground_kn == FieldState.Value(42)
    assert body.position_accuracy is False
    assert body.longitude_deg.value == pytest.approx(-6.278843, abs=1e-6)
    assert body.latitude_deg.value == pytest.approx(58.144, abs=1e-6)
    assert body.course_over_ground_deg.value == pytest.approx(154.5, abs=1e-4)
    assert body.timestamp == FieldState.Value(Timestamp.Second(15))
    assert body.altitude_sensor == AltitudeSensor.GNSS
    assert body.dte is True
    assert body.assigned_flag is False
    assert body.raim is False
    assert body.radio_status == 0x8270


def test_aid_to_navigation_report_gpsd_t21_1() -> None:
    # A two-fragment Type 21 payload (346 bits, misaligned fill) decodes to
    # AidToNavigationReport with type_tag "type21". Expected values are the
    # gpsd .chk entries for T21-1; the 12-character name extension ends in
    # a trailing @ that the trim removes.
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE21_GPSD_T21_1_FRAG1 + AIVDM_TYPE21_GPSD_T21_1_FRAG2)
    msgs = list(p)
    assert len(msgs) == 1
    assert msgs[0].type_tag == "type21"
    body = msgs[0].body
    assert isinstance(body, AidToNavigationReport)
    assert body.mmsi == 123456789
    assert body.aton_type == AtonType.CARDINAL_MARK_NORTH
    assert body.name == FieldState.Value("CHINA ROSE MURPHY EXPRESS ALERT")
    assert body.position_accuracy is False
    assert body.longitude_deg.value == pytest.approx(-122.698592, abs=1e-6)
    assert body.latitude_deg.value == pytest.approx(47.920618, abs=1e-6)
    assert body.dimensions == Dimensions(
        to_bow_m=5, to_stern_m=5, to_port_m=5, to_starboard_m=5
    )
    assert body.epfd == FieldState.Value(EpfdType.GPS)
    assert body.timestamp == FieldState.Value(Timestamp.Second(50))
    assert body.off_position is False
    assert body.aton_status == 165
    assert body.raim is False
    assert body.virtual_aton is False
    assert body.assigned_flag is False


def test_base_station_report_shape() -> None:
    p = BaseStationReport(mmsi=2576189, year=2020, month=6, latitude_deg=59.5, epfd=EpfdType.GPS)
    assert p.mmsi == 2576189
    assert p.year == FieldState.Value(2020)
    assert p.month == FieldState.Value(6)
    assert p.latitude_deg.value == pytest.approx(59.5)
    assert p.epfd == FieldState.Value(EpfdType.GPS)
    # Defaults:
    assert p.day == FieldState.NotAvailable()
    assert p.second == FieldState.NotAvailable()
    assert p.longitude_deg == FieldState.NotAvailable()
    assert p.position_accuracy is False
    assert p.raim is False
    assert p.radio_status == 0


@pytest.mark.parametrize(("sentence", "type_tag"), [(AIVDM_TYPE4, "type4"), (AIVDM_TYPE11, "type11")])
def test_base_station_report_decodes_types_4_and_11(sentence: bytes, type_tag: str) -> None:
    p = AisParser.streaming()
    p.feed(sentence)
    msgs = list(p)
    assert len(msgs) == 1
    assert msgs[0].type_tag == type_tag
    body = msgs[0].body
    assert isinstance(body, BaseStationReport)
    assert body.mmsi == 2576189
    assert body.year == FieldState.Value(2020)
    assert body.month == FieldState.Value(6)
    assert body.day == FieldState.Value(1)
    assert body.hour == FieldState.Value(0)
    assert body.minute == FieldState.Value(0)
    assert body.second == FieldState.Value(0)
    assert body.position_accuracy is False
    assert body.longitude_deg.value == pytest.approx(10.487328, abs=1e-6)
    assert body.latitude_deg.value == pytest.approx(59.422543, abs=1e-6)
    assert body.epfd == FieldState.Value(EpfdType.INTERNAL_GNSS)
    assert body.raim is True


def test_long_range_position_report_shape() -> None:
    p = LongRangePositionReport(
        mmsi=577305000,
        navigation_status=NavStatus.MOORED,
        latitude_deg=5.0,
        speed_over_ground_kn=12,
    )
    assert p.mmsi == 577305000
    assert p.navigation_status == FieldState.Value(NavStatus.MOORED)
    assert p.latitude_deg.value == pytest.approx(5.0)
    assert p.speed_over_ground_kn == FieldState.Value(12)
    # Defaults:
    assert p.longitude_deg == FieldState.NotAvailable()
    assert p.course_over_ground_deg == FieldState.NotAvailable()
    assert p.position_accuracy is False
    assert p.raim is False
    assert p.high_position_latency is True


def test_long_range_position_report_decodes_type_27() -> None:
    p = AisParser.streaming()
    p.feed(AIVDM_TYPE27)
    msgs = list(p)
    assert len(msgs) == 1
    assert msgs[0].type_tag == "type27"
    body = msgs[0].body
    assert isinstance(body, LongRangePositionReport)
    assert body.mmsi == 577305000
    assert body.position_accuracy is True
    assert body.raim is False
    assert body.navigation_status == FieldState.Value(NavStatus.MOORED)
    assert body.longitude_deg.value == pytest.approx(-4000 / 600)
    assert body.latitude_deg.value == pytest.approx(5.0)
    assert body.speed_over_ground_kn == FieldState.Value(12)
    assert body.course_over_ground_deg == FieldState.Value(223)
    assert body.high_position_latency is True


# ---------- reassembly clock ----------


def test_ais_auto_clock_reads_time() -> None:
    # timeout_ms triggers the "auto" clock path. Patch time.monotonic_ns
    # and assert the parser calls it.
    with patch("time.monotonic_ns", return_value=0) as mock_now:
        p = AisParser.streaming(timeout_ms=60_000)  # clock="auto" default
        p.feed(AIVDM_TYPE1)
        list(p)
        assert mock_now.called


def test_ais_manual_clock_never_reads_time() -> None:
    # CRITICAL: the "manual" clock must never touch time.monotonic_ns.
    # This is the testability contract that lets users replay historical
    # AIS data deterministically without wall-clock interference.
    with patch("time.monotonic_ns") as mock_now:
        p = AisParser.streaming(timeout_ms=60_000, clock="manual")
        p.tick(now_ms=1_000_000)
        p.feed(AIVDM_TYPE1)
        list(p)
        mock_now.assert_not_called()


def test_ais_lenient_iteration_raises_a_clock_error() -> None:
    # Lenient iteration skips a `MarlinError` and nothing else, so the
    # error of a clock that cannot be read is raised. The clock fails once:
    # iteration that skipped the error would read the clock again and
    # yield the message without raising.
    clock_reads = 0

    def fail_first_read() -> int:
        nonlocal clock_reads
        clock_reads += 1
        if clock_reads == 1:
            raise RuntimeError("clock failed")
        return 0

    with patch("time.monotonic_ns", side_effect=fail_first_read):
        p = AisParser.streaming(timeout_ms=60_000)  # clock="auto" default
        p.feed(AIVDM_TYPE1)
        with pytest.raises(RuntimeError, match="clock failed"):
            list(p)


def test_ais_tick_on_auto_raises() -> None:
    p = AisParser.streaming(timeout_ms=60_000, clock="auto")
    with pytest.raises(ValueError, match='only valid when clock="manual"'):
        p.tick(now_ms=1000)


@pytest.mark.parametrize("clock", get_args(ClockMode))
def test_ais_parser_takes_each_clock_mode(clock: ClockMode) -> None:
    """`ClockMode` is a copy of the strings the bindings accept; this
    holds each member to them. A string the bindings gain is not caught:
    they export no list of what they accept."""
    # The annotation is checked too: mypy and pyright fail these calls
    # when the stub types `clock` as anything narrower than the alias.
    assert isinstance(AisParser.one_shot(clock=clock), AisParser)
    assert isinstance(AisParser.streaming(clock=clock), AisParser)


@pytest.mark.parametrize("clock", ["system", "Auto", ""])
def test_ais_parser_raises_for_a_string_that_is_no_clock_mode(clock: str) -> None:
    # Each `type: ignore` is checked too: mypy reports it as unused when
    # the stub types `clock` wide enough to take a `str`.
    message = f"^clock must be 'auto' or 'manual', got \"{clock}\"$"

    with pytest.raises(ValueError, match=message):
        AisParser.one_shot(clock=clock)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match=message):
        AisParser.streaming(clock=clock)  # type: ignore[arg-type]


def test_ais_parser_raises_for_a_clock_of_none() -> None:
    # `None` is no clock mode: leaving `clock` out is the one way to ask
    # for the default. Each `type: ignore` is checked too: mypy reports it
    # as unused when the stub types `clock` wide enough to take `None`.
    # The message is pyo3's own and names the type. The name of the argument
    # is a note of the exception, which Python has from 3.11; on 3.10
    # nothing names it.
    message = "^'None' is not an instance of 'str'"

    with pytest.raises(TypeError, match=message) as one_shot:
        AisParser.one_shot(clock=None)  # type: ignore[arg-type]
    with pytest.raises(TypeError, match=message) as streaming:
        AisParser.streaming(clock=None)  # type: ignore[arg-type]

    if sys.version_info >= (3, 11):
        assert any("'clock'" in note for note in one_shot.value.__notes__)
        assert any("'clock'" in note for note in streaming.value.__notes__)


def test_ais_parser_reads_time_when_clock_is_left_out() -> None:
    # The default clock mode is "auto" for each constructor: with an age
    # limit set, a pull reads `time.monotonic_ns` once, with nothing fed.
    with patch("time.monotonic_ns", return_value=0) as mock_now:
        AisParser.one_shot(timeout_ms=60_000).next_message()
        assert mock_now.call_count == 1

        AisParser.streaming(timeout_ms=60_000).next_message()
        assert mock_now.call_count == 2


def test_ais_parser_takes_the_clock_by_keyword_alone() -> None:
    message = "takes from 0 to 1 positional arguments but 2 were given"

    with pytest.raises(TypeError, match=message):
        AisParser.one_shot(60_000, "manual")  # type: ignore[call-arg]
    with pytest.raises(TypeError, match=message):
        AisParser.streaming(60_000, "manual")  # type: ignore[call-arg]


def test_ais_manual_tick_past_timeout_raises_on_next_message() -> None:
    # Fragment 1 of a 2-fragment message at t=0; the clock then jumps past
    # the timeout. tick() discards the partial and the timeout surfaces
    # as PartialDiscardedError from the next next_message().
    p = AisParser.streaming(timeout_ms=1_000, clock="manual")
    p.tick(now_ms=0)
    p.feed(aivdm(2, 1, 1, "A", b"XXXXXXX", 0))
    assert p.next_message() is None
    p.tick(now_ms=5_000)
    with pytest.raises(PartialDiscardedError, match=r"timed out, fragments held: 1") as raised:
        p.next_message()
    record = raised.value.partial
    assert isinstance(record, DiscardedPartial)
    assert record.cause == "timed_out"
    assert record.fragments == 1
    assert record.channel == b"A"
    assert record.sequential_id == 1
    assert p.next_message() is None


def test_ais_replaced_partial_raises_with_cause_and_fragment_count() -> None:
    # Fragments 1 and 2 of a 3-fragment message, then a new fragment 1 on
    # the same channel and sequential id: the partial is replaced, which
    # was silent before 0.4.0.
    p = AisParser.streaming()
    p.feed(aivdm(3, 1, 1, "A", b"XXXXXXX", 0))
    p.feed(aivdm(3, 2, 1, "A", b"XXXXXXX", 0))
    p.feed(aivdm(2, 1, 1, "A", b"XXXXXXX", 0))
    with pytest.raises(PartialDiscardedError, match=r"replaced, fragments held: 2") as raised:
        p.next_message()
    record = raised.value.partial
    assert isinstance(record, DiscardedPartial)
    assert record.cause == "replaced"
    assert record.fragments == 2
    assert record.channel == b"A"
    assert record.sequential_id == 1
    assert p.next_message() is None


def test_ais_out_of_order_on_a_partial_raises_twice() -> None:
    # Fragment 3 where 2 is expected: one error for the fragment, then one
    # for the partial it discarded.
    p = AisParser.streaming()
    p.feed(aivdm(3, 1, 1, "A", b"XXXXXXX", 0))
    p.feed(aivdm(3, 3, 1, "A", b"XXXXXXX", 0))
    with pytest.raises(ReassemblyError, match=r"fragments out of order") as raised:
        p.next_message()
    assert type(raised.value) is ReassemblyError
    with pytest.raises(
        PartialDiscardedError, match=r"out of order, fragments held: 1"
    ) as discarded:
        p.next_message()
    record = discarded.value.partial
    assert isinstance(record, DiscardedPartial)
    assert record.cause == "out_of_order"
    assert record.fragments == 1
    assert record.channel == b"A"
    assert record.sequential_id == 1
    assert p.next_message() is None


def test_ais_evicted_partial_raises_with_its_discard_record() -> None:
    # A parser holds 16 partials. The first fragments of 17 messages, each
    # on its own channel and sequential id, evict the oldest partial.
    keys = [("A", seq_id) for seq_id in range(10)] + [("B", seq_id) for seq_id in range(7)]
    p = AisParser.streaming()
    for channel, seq_id in keys:
        p.feed(aivdm(2, 1, seq_id, channel, b"XXXXXXX", 0))
    with pytest.raises(PartialDiscardedError, match=r"evicted, fragments held: 1") as raised:
        p.next_message()
    record = raised.value.partial
    assert isinstance(record, DiscardedPartial)
    assert record.cause == "evicted"
    assert record.fragments == 1
    assert record.channel == b"A"
    assert record.sequential_id == 0
    assert p.next_message() is None


def test_ais_fragment_out_of_order_with_no_partial_open_discards_nothing() -> None:
    # Fragment 2 with no partial open on its channel and sequential id:
    # the error of the fragment, and no discard record after it.
    p = AisParser.streaming()
    p.feed(aivdm(2, 2, 1, "A", b"XXXXXXX", 0))
    with pytest.raises(ReassemblyError, match=r"fragments out of order") as raised:
        p.next_message()
    assert type(raised.value) is ReassemblyError
    assert p.next_message() is None


def test_ais_discard_record_of_a_partial_with_no_channel_has_none() -> None:
    # The channel field is empty in both sentences; the second replaces
    # the partial the first opened.
    p = AisParser.streaming()
    p.feed(aivdm(2, 1, 1, None, b"XXXXXXX", 0))
    p.feed(aivdm(2, 1, 1, None, b"XXXXXXX", 0))
    with pytest.raises(PartialDiscardedError, match=r"replaced, fragments held: 1") as raised:
        p.next_message()
    assert raised.value.partial.channel is None
    assert raised.value.partial.sequential_id == 1


def _replaced_partial(seq_id: int) -> DiscardedPartial:
    # The discard record of a partial of two fragments, replaced.
    p = AisParser.streaming()
    p.feed(aivdm(3, 1, seq_id, "A", b"XXXXXXX", 0))
    p.feed(aivdm(3, 2, seq_id, "A", b"XXXXXXX", 0))
    p.feed(aivdm(2, 1, seq_id, "A", b"XXXXXXX", 0))
    with pytest.raises(PartialDiscardedError, match=r"replaced, fragments held: 2") as raised:
        p.next_message()
    return raised.value.partial


def _parser_that_replaced_a_partial() -> AisParser:
    p = AisParser.streaming()
    p.feed(aivdm(2, 1, 1, "A", b"XXXXXXX", 0))
    p.feed(aivdm(2, 1, 1, "A", b"XXXXXXX", 0))
    return p


def _parser_that_timed_out_a_partial() -> AisParser:
    # The pull before the tick is what opens the partial.
    p = AisParser.streaming(timeout_ms=1_000, clock="manual")
    p.tick(now_ms=0)
    p.feed(aivdm(2, 1, 1, "A", b"XXXXXXX", 0))
    assert p.next_message() is None
    p.tick(now_ms=5_000)
    return p


def _parser_that_evicted_a_partial() -> AisParser:
    p = AisParser.streaming()
    for channel, seq_id in [("A", n) for n in range(10)] + [("B", n) for n in range(7)]:
        p.feed(aivdm(2, 1, seq_id, channel, b"XXXXXXX", 0))
    return p


def _parser_that_fed_a_partial_a_fragment_out_of_order() -> AisParser:
    p = AisParser.streaming()
    p.feed(aivdm(3, 1, 1, "A", b"XXXXXXX", 0))
    p.feed(aivdm(3, 3, 1, "A", b"XXXXXXX", 0))
    with pytest.raises(ReassemblyError, match=r"fragments out of order"):
        p.next_message()
    return p


PARSER_WITH_A_DISCARD: dict[DiscardCause, Callable[[], AisParser]] = {
    "replaced": _parser_that_replaced_a_partial,
    "timed_out": _parser_that_timed_out_a_partial,
    "evicted": _parser_that_evicted_a_partial,
    "out_of_order": _parser_that_fed_a_partial_a_fragment_out_of_order,
}


@pytest.mark.parametrize("cause", get_args(DiscardCause))
def test_ais_partial_is_discarded_for_each_discard_cause(cause: DiscardCause) -> None:
    """`DiscardCause` is a copy of the strings the bindings return; this
    holds each member to a discarded partial. A string the bindings gain
    is not caught: they export no list of what they return."""
    p = PARSER_WITH_A_DISCARD[cause]()
    with pytest.raises(PartialDiscardedError, match=r"discarded a partial") as raised:
        p.next_message()
    # The annotation is checked too: mypy and pyright fail this line when
    # the stub types `cause` as anything wider than the alias.
    read_back: DiscardCause = raised.value.partial.cause
    assert read_back == cause


def test_ais_discard_record_repr_names_its_four_properties() -> None:
    assert (
        repr(_replaced_partial(3))
        == "DiscardedPartial(cause='replaced', fragments=2, channel=b'A', sequential_id=3)"
    )


def test_ais_discard_record_is_frozen_and_only_a_parser_makes_one() -> None:
    record = _replaced_partial(3)
    with pytest.raises(
        AttributeError,
        match="attribute 'fragments' of 'marlin.ais.DiscardedPartial' objects is not writable",
    ):
        record.fragments = 5  # type: ignore[misc]
    with pytest.raises(
        TypeError, match="cannot create 'marlin.ais.DiscardedPartial' instances"
    ):
        DiscardedPartial()


def test_ais_manual_clock_starts_at_zero() -> None:
    # A fragment fed before the first tick() is stamped 0, so the first
    # tick past the timeout discards it: the same result as before 0.2.0.
    p = AisParser.streaming(timeout_ms=1_000, clock="manual")
    p.feed(aivdm(2, 1, 1, "A", b"XXXXXXX", 0))
    assert p.next_message() is None
    p.tick(now_ms=5_000)
    with pytest.raises(ReassemblyError, match=r"timed out, fragments held: 1"):
        p.next_message()


def test_ais_manual_tick_within_timeout_keeps_partial() -> None:
    p = AisParser.streaming(timeout_ms=10_000, clock="manual")
    p.tick(now_ms=0)
    p.feed(aivdm(2, 1, 1, "A", b"XXXXXXX", 0))
    assert p.next_message() is None
    p.tick(now_ms=5_000)
    assert p.next_message() is None


def test_ais_reassembly_out_of_order_raises() -> None:
    # Feed part 2 of a 2-fragment message without part 1 — the
    # reassembler emits ReassemblyError (subclass of AisError). Strict
    # iteration surfaces it; lenient would swallow.
    frag2 = aivdm(2, 2, 1, "A", b"XXXXXXX", 0)
    p = AisParser.streaming()
    p.feed(frag2)
    with pytest.raises(ReassemblyError, match=r"fragments out of order"):
        list(p.iter(strict=True))


def test_ais_lenient_iteration_skips_a_reassembly_error() -> None:
    # The same fragment out of order, then a whole message: lenient
    # iteration skips the `ReassemblyError` and yields the message.
    p = AisParser.streaming()
    p.feed(aivdm(2, 2, 1, "A", b"XXXXXXX", 0))
    p.feed(AIVDM_TYPE1)
    assert [m.type_tag for m in p] == ["type1"]


def test_ais_streaming_takes_the_maximum_line_length_by_keyword_alone() -> None:
    p = AisParser.streaming(max_line_len=16)
    p.feed(AIVDM_TYPE1)
    with pytest.raises(AisError, match="maximum line length of 16 bytes") as ei:
        p.next_message()
    cause = ei.value.__cause__
    assert isinstance(cause, EnvelopeError)
    assert cause.variant == "line_too_long"

    with pytest.raises(TypeError, match="takes from 0 to 1 positional arguments"):
        AisParser.streaming(None, 4096)  # type: ignore[call-arg, arg-type]


def test_ais_envelope_failure_is_an_ais_error_caused_by_the_envelope_error() -> None:
    # A sentence the envelope rejects raises an `AisError` whose
    # `__cause__` is the `EnvelopeError`, `variant` included.
    p = AisParser.streaming()
    p.feed(b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*FF\r\n")
    with pytest.raises(AisError, match="envelope error: checksum mismatch") as ei:
        p.next_message()
    cause = ei.value.__cause__
    assert isinstance(cause, EnvelopeError)
    assert cause.variant == "checksum_mismatch"


# ---------- payload length policy and corrections (ADR-0035) ----------


def assert_ais_error(
    err: AisError,
    variant: str,
    *,
    msg_type: int | None = None,
    total_bits: int | None = None,
    floor_bits: int | None = None,
    ceiling_bits: int | None = None,
) -> None:
    """Every `AisError` has all five attributes; the ones not given are None."""
    assert (
        err.variant,
        err.msg_type,
        err.total_bits,
        err.floor_bits,
        err.ceiling_bits,
    ) == (variant, msg_type, total_bits, floor_bits, ceiling_bits)


PAD_6 = AisDecodeOptions(short_payload=ShortPayload.Pad(6))


def test_decode_options_default_rejects_short_and_accepts_long() -> None:
    options = AisDecodeOptions()
    assert options.short_payload == ShortPayload.Reject()
    assert options.long_payload == LongPayload.ACCEPT
    assert AisParser.one_shot().options == options


def test_decode_options_keywords_and_builders_agree() -> None:
    by_keyword = AisDecodeOptions(
        short_payload=ShortPayload.Pad(6), long_payload=LongPayload.REJECT
    )
    by_builder = (
        AisDecodeOptions()
        .with_short_payload(ShortPayload.Pad(6))
        .with_long_payload(LongPayload.REJECT)
    )
    assert by_keyword == by_builder
    assert hash(by_keyword) == hash(by_builder)
    assert by_keyword.short_payload == ShortPayload.Pad(6)
    assert repr(by_keyword) == (
        "AisDecodeOptions(short_payload=ShortPayload.Pad(6), long_payload=LongPayload.REJECT)"
    )


def test_decode_options_take_keywords_only() -> None:
    with pytest.raises(TypeError):
        AisDecodeOptions(ShortPayload.Pad(6))  # type: ignore[call-arg]


def test_short_payload_variants_match_by_class() -> None:
    policy: ShortPayload = ShortPayload.Pad(max_bits=6)
    match policy:
        case ShortPayload.Pad(max_bits):
            assert max_bits == 6
        case _:
            raise AssertionError("expected ShortPayload.Pad")
    assert isinstance(ShortPayload.Reject(), ShortPayload)
    assert type(policy).__qualname__ == "ShortPayload.Pad"
    assert ShortPayload.Pad(6) != ShortPayload.Pad(5)
    assert ShortPayload.Reject() == ShortPayload.Reject()
    assert repr(ShortPayload.Reject()) == "ShortPayload.Reject()"


def test_short_payload_rejected_by_default() -> None:
    p = AisParser.one_shot()
    p.feed(AIVDM_TYPE18_162_BITS)
    with pytest.raises(AisError) as ei:
        p.next_message()
    assert str(ei.value) == "Type 18 payload has 162 bits, below the 168-bit floor"
    assert_ais_error(
        ei.value, "payload_below_floor", msg_type=18, total_bits=162, floor_bits=168
    )


def test_short_payload_padded_decodes_position_and_reports_correction() -> None:
    for parser in (AisParser.one_shot(options=PAD_6), AisParser.streaming(options=PAD_6)):
        parser.feed(AIVDM_TYPE18_162_BITS)
        msg = parser.next_message()
        assert msg is not None
        assert msg.type_tag == "type18"
        assert msg.corrections == (AisCorrection.PaddedShort(168, 162),)
        body = msg.body
        assert isinstance(body, PositionReportB)
        assert body.mmsi == 265_537_040
        assert body.longitude_deg.value == pytest.approx(17.13141, abs=1e-5)
        assert body.latitude_deg.value == pytest.approx(61.622838, abs=1e-5)


def test_short_payload_beyond_max_bits_still_fails() -> None:
    p = AisParser.one_shot(options=AisDecodeOptions(short_payload=ShortPayload.Pad(5)))
    p.feed(AIVDM_TYPE18_162_BITS)
    with pytest.raises(AisError) as ei:
        p.next_message()
    assert_ais_error(
        ei.value, "payload_below_floor", msg_type=18, total_bits=162, floor_bits=168
    )


def test_long_payload_accepted_by_default_reports_ignored_trailing() -> None:
    p = AisParser.one_shot()
    p.feed(AIVDM_TYPE27_168_BITS)
    msg = p.next_message()
    assert msg is not None
    assert msg.type_tag == "type27"
    (correction,) = msg.corrections
    match correction:
        case AisCorrection.IgnoredTrailing(ceiling_bits, total_bits):
            assert (ceiling_bits, total_bits) == (96, 168)
        case _:
            raise AssertionError("expected AisCorrection.IgnoredTrailing")


def test_long_payload_rejected_on_request() -> None:
    options = AisDecodeOptions(long_payload=LongPayload.REJECT)
    p = AisParser.streaming(options=options)
    p.feed(AIVDM_TYPE27_168_BITS)
    with pytest.raises(AisError) as ei:
        p.next_message()
    assert str(ei.value) == "Type 27 payload has 168 bits, above the 96-bit ceiling"
    assert_ais_error(
        ei.value, "payload_above_ceiling", msg_type=27, total_bits=168, ceiling_bits=96
    )


def test_payload_with_no_message_type_is_too_short() -> None:
    # One armor character less one fill bit: 5 bits, short of the 6-bit type.
    p = AisParser.one_shot(options=PAD_6)
    p.feed(aivdm(1, 1, None, "A", b"0", 1))
    with pytest.raises(AisError, match="too short") as ei:
        p.next_message()
    assert_ais_error(ei.value, "payload_too_short")


def test_bad_armor_character_names_its_variant_only() -> None:
    p = AisParser.one_shot()
    p.feed(aivdm(1, 1, None, "A", b"~~~", 0))
    with pytest.raises(AisError, match="invalid armor character") as ei:
        p.next_message()
    assert_ais_error(ei.value, "invalid_armor_char")


def test_envelope_failure_names_its_variant_and_keeps_the_cause() -> None:
    sentence = bytearray(AIVDM_TYPE1)
    sentence[-3] = ord("0") if sentence[-3] != ord("0") else ord("1")
    p = AisParser.one_shot()
    p.feed(bytes(sentence))
    with pytest.raises(AisError) as ei:
        p.next_message()
    assert_ais_error(ei.value, "envelope")
    assert isinstance(ei.value.__cause__, EnvelopeError)
    assert ei.value.__cause__.variant == "checksum_mismatch"


def test_reassembly_error_carries_the_ais_error_attributes() -> None:
    p = AisParser.streaming()
    p.feed(aivdm(2, 2, 1, "A", b"XXXXXXX", 0))
    with pytest.raises(ReassemblyError) as ei:
        p.next_message()
    assert_ais_error(ei.value, "reassembly_out_of_order")


def test_payload_inside_its_layout_has_no_corrections() -> None:
    p = AisParser.one_shot(options=PAD_6)
    p.feed(AIVDM_TYPE27)
    msg = p.next_message()
    assert msg is not None
    assert msg.corrections == ()


def test_ais_correction_equality_hash_and_repr() -> None:
    padded = AisCorrection.PaddedShort(floor_bits=168, total_bits=162)
    assert padded == AisCorrection.PaddedShort(168, 162)
    assert padded != AisCorrection.IgnoredTrailing(168, 162)
    assert hash(padded) == hash(AisCorrection.PaddedShort(168, 162))
    assert repr(padded) == "AisCorrection.PaddedShort(168, 162)"
    assert type(padded).__qualname__ == "AisCorrection.PaddedShort"


def test_ais_message_constructor_takes_corrections() -> None:
    body = Other(msg_type=63, raw_payload=b"\x00", total_bits=8)
    trailing = AisCorrection.IgnoredTrailing(96, 168)
    msg = AisMessage(
        is_own_ship=False, type_tag="other", body=body, corrections=[trailing]
    )
    assert msg.corrections == (trailing,)
    assert "corrections=(AisCorrection.IgnoredTrailing(96, 168),)" in repr(msg)
    bare = AisMessage(is_own_ship=False, type_tag="other", body=body)
    assert bare.corrections == ()

