"""Frozen dataclass mirrors of marlin's typed messages.

Useful for pattern matching and any tooling that consumes plain Python
dataclasses (msgspec, pydantic-via-validators, attrs adapters). The
dataclass mirror of a message takes its fields by keyword only, in a
call and in a class pattern (`case Hdt(talker=t)`): a later version can
add one between two others, with a default. The mirror of a value
type, such as `UtcTime`, and the mirror of a variant class take theirs
in position. For JSON, pair `dataclasses.asdict()` with a `default=`
handler — several mirrors carry `bytes` fields (`RawSentence.fields`,
`TagBlock.content`, `Psxn.token`, `PrdidRaw.fields`,
`Other.raw_payload`) which `json.dumps` cannot encode natively:

    json.dumps(
        dataclasses.asdict(to_dataclass(msg)),
        default=lambda v: v.hex() if isinstance(v, bytes) else str(v),
    )

The runtime PyO3 message types are immutable too, but they are foreign
classes — `dataclasses.asdict()` cannot introspect them. Convert with
`to_dataclass(msg)` to get a frozen-dataclass equivalent.

Where a property holds an enum (GgaFixQuality, NavStatus, EpfdType,
etc.), the field of the mirror holds the member's integer value for
JSON-friendly output, inside the field-state mirror where the property
is a `FieldState`.

A dataclass mirror has the qualified name of its binding class, and
each of its fields has the name of a property of that class;
`to_dataclass` relies on both to convert without a per-class function.
A variant class of a sum type (`RateOfTurn.DegPerMin`) is mirrored by a
dataclass nested under a namespace class of the sum type's name. The
mirror of a variant class of `FieldState` is the one that has the bare
name instead (`Value`), since `FieldState` here is the union of the
five. One binding class of a message has no dataclass mirror of its
own: `marlin.envelope.TagBlocks`, a sequence, becomes a tuple of
`TagBlock` dataclass mirrors. The classes of the TAG block group
assembler (`Grouping`, `Grouped`, `TagBlockGroup`, `DiscardedGroup`)
are working objects and have none: `to_dataclass` raises `TypeError`
for one, and the lines of a group convert one by one.
`marlin.ais.TaggedAisMessage` has none either: convert its `message`
and its `tag_blocks`. `marlin.ais.DiscardedPartial`, the discard
record of a `PartialDiscardedError`, is a working object too and has
none. To add a message,
write its dataclass here and export it.
`tests/unit/test_dataclass_agreement.py` checks the pairing.
"""

from __future__ import annotations

from dataclasses import dataclass, field, fields, is_dataclass
from typing import (
    Generic,
    Iterable,
    Literal,
    Optional,
    SupportsInt,
    Tuple,
    TypeGuard,
    TypeVar,
    Union,
)

from .ais import TypeTag
from .nmea import PrdidVariant

_T = TypeVar("_T")


# ---------- field state ----------

# Mirrors of the five `marlin.field.FieldState` variant classes. `kind` is
# the state tag the binding class reports, kept keyword-only so the
# generated `__match_args__` is the payload alone, as on the binding class;
# `asdict` yields `{"kind": "value", "value": 10.2}` for a `Value`.


@dataclass(frozen=True, slots=True)
class Value(Generic[_T]):
    """Dataclass mirror of marlin.field.FieldState.Value."""

    value: _T
    kind: Literal["value"] = field(default="value", kw_only=True)


@dataclass(frozen=True, slots=True)
class AtLeast(Generic[_T]):
    """Dataclass mirror of marlin.field.FieldState.AtLeast."""

    bound: _T
    kind: Literal["at_least"] = field(default="at_least", kw_only=True)


@dataclass(frozen=True, slots=True)
class NotAvailable(Generic[_T]):
    """Dataclass mirror of marlin.field.FieldState.NotAvailable."""

    kind: Literal["not_available"] = field(default="not_available", kw_only=True)


@dataclass(frozen=True, slots=True)
class SenderError(Generic[_T]):
    """Dataclass mirror of marlin.field.FieldState.SenderError."""

    code: int
    kind: Literal["sender_error"] = field(default="sender_error", kw_only=True)


@dataclass(frozen=True, slots=True)
class Invalid(Generic[_T]):
    """Dataclass mirror of marlin.field.FieldState.Invalid.

    `code` is None for a field with no wire integer.
    """

    code: Optional[int]
    kind: Literal["invalid"] = field(default="invalid", kw_only=True)


FieldState = Union[Value[_T], AtLeast[_T], NotAvailable[_T], SenderError[_T], Invalid[_T]]


# ---------- shared value types ----------


@dataclass(frozen=True)
class UtcTime:
    """Dataclass mirror of marlin.nmea.UtcTime."""

    hour: int
    minute: int
    second: int
    millisecond: int


@dataclass(frozen=True)
class UtcDate:
    """Dataclass mirror of marlin.nmea.UtcDate (RMC `ddmmyy` field).

    `year_yy` is the raw two-digit year — caller applies century resolution.
    """

    day: int
    month: int
    year_yy: int


@dataclass(frozen=True)
class Eta:
    """Dataclass mirror of marlin.ais.Eta. Each of its fields is a `FieldState[int]`."""

    month: FieldState[int]
    day: FieldState[int]
    hour: FieldState[int]
    minute: FieldState[int]


@dataclass(frozen=True)
class ManufacturerId:
    """Dataclass mirror of marlin.ais.ManufacturerId.

    `mnemonic_code` is a `FieldState[str]`; `unit_model_code` and
    `unit_serial_number` are each a `FieldState[int]`.
    """

    mnemonic_code: FieldState[str]
    unit_model_code: FieldState[int]
    unit_serial_number: FieldState[int]


@dataclass(frozen=True)
class Dimensions:
    """Dataclass mirror of marlin.ais.Dimensions.

    Each of its fields is a `FieldState[int]`; the maximum of a wire field
    is the over-range bound `AtLeast(511)` / `AtLeast(63)`.
    """

    to_bow_m: FieldState[int]
    to_stern_m: FieldState[int]
    to_port_m: FieldState[int]
    to_starboard_m: FieldState[int]


# ---------- mirrors of the AIS variant classes ----------

# Mirrors of the variant classes of `marlin.ais.RateOfTurn`, `Timestamp`
# and `Type24BExtent`, nested under a namespace class named like the sum
# type so that `Timestamp.PositioningStatus` and `Type24BExtent.Dimensions`
# do not collide with the `PositioningStatus` enum and the `Dimensions`
# value type. An enum payload is the member's integer value. The converter
# finds a mirror by the binding class's qualified name.

# `Type24BExtent.Dimensions` shadows the value type inside its namespace.
_Dimensions = Dimensions


class RateOfTurn:
    """Namespace of the mirrors of marlin.ais.RateOfTurn's variant classes."""

    @dataclass(frozen=True, slots=True)
    class DegPerMin:
        """Dataclass mirror of marlin.ais.RateOfTurn.DegPerMin."""

        deg_per_min: float

    @dataclass(frozen=True, slots=True)
    class NoIndicator:
        """Dataclass mirror of marlin.ais.RateOfTurn.NoIndicator.

        `direction` is the `TurnDirection` member's integer value.
        """

        direction: int


class Timestamp:
    """Namespace of the mirrors of marlin.ais.Timestamp's variant classes."""

    @dataclass(frozen=True, slots=True)
    class Second:
        """Dataclass mirror of marlin.ais.Timestamp.Second."""

        second: int

    @dataclass(frozen=True, slots=True)
    class PositioningStatus:
        """Dataclass mirror of marlin.ais.Timestamp.PositioningStatus.

        `status` is the `PositioningStatus` member's integer value, the
        timestamp wire code 61, 62 or 63.
        """

        status: int


class Type24BExtent:
    """Namespace of the mirrors of marlin.ais.Type24BExtent's variant classes."""

    @dataclass(frozen=True, slots=True)
    class Dimensions:
        """Dataclass mirror of marlin.ais.Type24BExtent.Dimensions."""

        dimensions: _Dimensions

    @dataclass(frozen=True, slots=True)
    class MothershipMmsi:
        """Dataclass mirror of marlin.ais.Type24BExtent.MothershipMmsi."""

        mmsi: int


# ---------- AIS decode corrections ----------


class AisCorrection:
    """Namespace of the mirrors of marlin.ais.AisCorrection's variant classes."""

    @dataclass(frozen=True, slots=True)
    class PaddedShort:
        """Dataclass mirror of marlin.ais.AisCorrection.PaddedShort."""

        floor_bits: int
        total_bits: int

    @dataclass(frozen=True, slots=True)
    class IgnoredTrailing:
        """Dataclass mirror of marlin.ais.AisCorrection.IgnoredTrailing."""

        ceiling_bits: int
        total_bits: int


# ---------- envelope dataclass mirror ----------


@dataclass(frozen=True, kw_only=True)
class TagBlock:
    """Dataclass mirror of marlin.envelope.TagBlock."""

    content: bytes
    checksum_ok: bool
    source: Optional[bytes]
    unix_time: Optional[int]
    fields: Tuple[Tuple[bytes, bytes], ...]


@dataclass(frozen=True, kw_only=True)
class RawSentence:
    """Dataclass mirror of marlin.envelope.RawSentence.

    `fields` uses Tuple to preserve frozen-ness (lists are mutable).
    `tag_blocks` is the TAG block run as a tuple of `TagBlock` dataclass
    mirrors, in the order sent: a `marlin.envelope.TagBlocks` has no
    dataclass mirror of its own, so what it reads for the whole TAG block
    run (`source`, `unix_time`, `checksums_ok`) is read from it before
    the conversion.
    """

    start_delimiter: bytes
    talker: Optional[bytes]
    sentence_type: str
    fields: Tuple[bytes, ...]
    tag_blocks: Tuple[TagBlock, ...]
    checksum_ok: bool
    raw: bytes


# ---------- NMEA dataclass mirrors ----------

# From `Gga` to `PrdidRollPitchHeading`, every field but `talker` and those
# of `Unknown` is a `FieldState` mirror. An enum payload is stored as the
# member's integer value (`int(member)`) for JSON-friendly output, so
# `fix_quality` is `FieldState[int]`, not `FieldState[GgaFixQuality]`.


@dataclass(frozen=True, kw_only=True)
class Gga:
    """Dataclass mirror of marlin.nmea.Gga.

    `fix_quality` carries the enum member's int value for JSON
    compatibility.
    """

    talker: Optional[bytes]
    utc: FieldState[UtcTime]
    latitude_deg: FieldState[float]
    longitude_deg: FieldState[float]
    fix_quality: FieldState[int]
    satellites_used: FieldState[int]
    hdop: FieldState[float]
    altitude_m: FieldState[float]
    geoid_separation_m: FieldState[float]
    dgps_age_s: FieldState[float]
    dgps_station_id: FieldState[int]


@dataclass(frozen=True, kw_only=True)
class Vtg:
    """Dataclass mirror of marlin.nmea.Vtg.

    `mode` carries the enum member's int value for JSON compatibility.
    """

    talker: Optional[bytes]
    course_true_deg: FieldState[float]
    course_magnetic_deg: FieldState[float]
    speed_kn: FieldState[float]
    speed_kmh: FieldState[float]
    mode: FieldState[int]


@dataclass(frozen=True, kw_only=True)
class Hdt:
    """Dataclass mirror of marlin.nmea.Hdt."""

    talker: Optional[bytes]
    heading_true_deg: FieldState[float]


@dataclass(frozen=True, kw_only=True)
class Rmc:
    """Dataclass mirror of marlin.nmea.Rmc.

    `status`, `mode` and `nav_status` carry the enum member's int value
    for JSON compatibility. `mode` and `nav_status` are not
    available on sentences that predate NMEA 2.3 / 4.10 respectively.
    """

    talker: Optional[bytes]
    utc: FieldState[UtcTime]
    status: FieldState[int]
    latitude_deg: FieldState[float]
    longitude_deg: FieldState[float]
    speed_kn: FieldState[float]
    course_true_deg: FieldState[float]
    date: FieldState[UtcDate]
    magnetic_variation_deg: FieldState[float]
    mode: FieldState[int]
    nav_status: FieldState[int]


@dataclass(frozen=True, kw_only=True)
class Gll:
    """Dataclass mirror of marlin.nmea.Gll.

    `status` and `mode` carry the enum member's int value for JSON
    compatibility.
    """

    talker: Optional[bytes]
    latitude_deg: FieldState[float]
    longitude_deg: FieldState[float]
    utc: FieldState[UtcTime]
    status: FieldState[int]
    mode: FieldState[int]


@dataclass(frozen=True, kw_only=True)
class Hdg:
    """Dataclass mirror of marlin.nmea.Hdg."""

    talker: Optional[bytes]
    heading_magnetic_deg: FieldState[float]
    deviation_deg: FieldState[float]
    variation_deg: FieldState[float]


@dataclass(frozen=True, kw_only=True)
class Ttm:
    """Dataclass mirror of marlin.nmea.Ttm.

    `bearing_reference`, `course_reference`, `units`, `status` and
    `acquisition` carry the enum member's int value for JSON
    compatibility.
    """

    talker: Optional[bytes]
    target_number: FieldState[int]
    distance: FieldState[float]
    bearing_deg: FieldState[float]
    bearing_reference: FieldState[int]
    speed: FieldState[float]
    course_deg: FieldState[float]
    course_reference: FieldState[int]
    cpa: FieldState[float]
    tcpa_min: FieldState[float]
    units: FieldState[int]
    name: FieldState[str]
    status: FieldState[int]
    reference_target: FieldState[bool]
    utc_time: FieldState[UtcTime]
    acquisition: FieldState[int]


@dataclass(frozen=True, kw_only=True)
class Tll:
    """Dataclass mirror of marlin.nmea.Tll.

    `status` carries the enum member's int value for JSON compatibility.
    """

    talker: Optional[bytes]
    target_number: FieldState[int]
    latitude_deg: FieldState[float]
    longitude_deg: FieldState[float]
    name: FieldState[str]
    utc_time: FieldState[UtcTime]
    status: FieldState[int]
    reference_target: FieldState[bool]


@dataclass(frozen=True, kw_only=True)
class Unknown:
    """Dataclass mirror of marlin.nmea.Unknown."""

    talker: Optional[bytes]
    sentence_type: str


@dataclass(frozen=True, kw_only=True)
class Psxn:
    """Dataclass mirror of marlin.nmea.Psxn."""

    id: FieldState[int]
    token: FieldState[bytes]
    roll_deg: FieldState[float]
    pitch_deg: FieldState[float]
    heave_m: FieldState[float]


@dataclass(frozen=True, kw_only=True)
class PrdidPitchRollHeading:
    """Dataclass mirror of marlin.nmea.PrdidPitchRollHeading."""

    pitch_deg: FieldState[float]
    roll_deg: FieldState[float]
    heading_deg: FieldState[float]


@dataclass(frozen=True, kw_only=True)
class PrdidRollPitchHeading:
    """Dataclass mirror of marlin.nmea.PrdidRollPitchHeading."""

    roll_deg: FieldState[float]
    pitch_deg: FieldState[float]
    heading_deg: FieldState[float]


@dataclass(frozen=True, kw_only=True)
class PrdidRaw:
    """Dataclass mirror of marlin.nmea.PrdidRaw.

    `fields` uses Tuple to preserve frozen-ness.
    """

    fields: Tuple[bytes, ...]


@dataclass(frozen=True, kw_only=True)
class Prdid:
    """Dataclass mirror of marlin.nmea.Prdid (tagged union).

    `variant` is one of the `marlin.nmea.PrdidVariant` strings (e.g.
    "pitch_roll_heading").
    `body` is one of PrdidPitchRollHeading, PrdidRollPitchHeading, or PrdidRaw.
    """

    variant: PrdidVariant
    body: Union[PrdidPitchRollHeading, PrdidRollPitchHeading, PrdidRaw]


# ---------- AIS dataclass mirrors ----------

# Every field of these mirrors that the wire can leave without a value is a
# `FieldState` mirror; an enum payload is stored as the member's integer
# value.


@dataclass(frozen=True, kw_only=True)
class PositionReportA:
    """Dataclass mirror of marlin.ais.PositionReportA (Types 1/2/3).

    `navigation_status`, `special_manoeuvre` and `transmit_power` carry
    the enum member's int value (the wire code). `rate_of_turn` and
    `timestamp` carry the `RateOfTurn` and `Timestamp` variant mirrors.
    """

    mmsi: int
    navigation_status: FieldState[int]
    rate_of_turn: FieldState[Union[RateOfTurn.DegPerMin, RateOfTurn.NoIndicator]]
    speed_over_ground_kn: FieldState[float]
    position_accuracy: bool
    longitude_deg: FieldState[float]
    latitude_deg: FieldState[float]
    course_over_ground_deg: FieldState[float]
    true_heading_deg: FieldState[int]
    timestamp: FieldState[Union[Timestamp.Second, Timestamp.PositioningStatus]]
    special_manoeuvre: FieldState[int]
    transmit_power: int
    raim: bool
    radio_status: int


@dataclass(frozen=True, kw_only=True)
class StaticAndVoyageA:
    """Dataclass mirror of marlin.ais.StaticAndVoyageA (Type 5).

    `ais_version` and the `epfd` payload are int (wire codes), and the
    `ship_type` payload is the int Table 51 code of the `ShipType`.
    `dimensions` and `eta` are always present (non-Optional) per the Rust
    type, each of their fields a `FieldState`.
    """

    mmsi: int
    ais_version: int
    imo_number: FieldState[int]
    call_sign: FieldState[str]
    vessel_name: FieldState[str]
    ship_type: FieldState[int]
    dimensions: Dimensions
    epfd: FieldState[int]
    eta: Eta
    draught_m: FieldState[float]
    destination: FieldState[str]
    dte: FieldState[bool]


@dataclass(frozen=True, kw_only=True)
class SarAircraftPositionReport:
    """Dataclass mirror of marlin.ais.SarAircraftPositionReport (Type 9).

    `altitude_m` and `speed_over_ground_kn` are whole metres / whole knots;
    an over-range code is the `AtLeast` mirror. `altitude_sensor` is int
    (wire code: GNSS = 0, BAROMETRIC = 1).
    """

    mmsi: int
    altitude_m: FieldState[int]
    speed_over_ground_kn: FieldState[int]
    position_accuracy: bool
    longitude_deg: FieldState[float]
    latitude_deg: FieldState[float]
    course_over_ground_deg: FieldState[float]
    timestamp: FieldState[Union[Timestamp.Second, Timestamp.PositioningStatus]]
    altitude_sensor: int
    dte: bool
    assigned_flag: bool
    raim: bool
    radio_status: int


@dataclass(frozen=True, kw_only=True)
class PositionReportB:
    """Dataclass mirror of marlin.ais.PositionReportB (Type 18).

    `transmit_power` is int (wire code).
    """

    mmsi: int
    speed_over_ground_kn: FieldState[float]
    position_accuracy: bool
    longitude_deg: FieldState[float]
    latitude_deg: FieldState[float]
    course_over_ground_deg: FieldState[float]
    true_heading_deg: FieldState[int]
    timestamp: FieldState[Union[Timestamp.Second, Timestamp.PositioningStatus]]
    transmit_power: int
    class_b_cs_flag: bool
    class_b_display_flag: bool
    class_b_dsc_flag: bool
    class_b_band_flag: bool
    class_b_message22_flag: bool
    assigned_flag: bool
    raim: bool
    radio_status: int


@dataclass(frozen=True, kw_only=True)
class ExtendedPositionReportB:
    """Dataclass mirror of marlin.ais.ExtendedPositionReportB (Type 19).

    The `epfd` payload is int (wire code), and the `ship_type` payload is
    the int Table 51 code of the `ShipType`. `dimensions` is always present.
    """

    mmsi: int
    speed_over_ground_kn: FieldState[float]
    position_accuracy: bool
    longitude_deg: FieldState[float]
    latitude_deg: FieldState[float]
    course_over_ground_deg: FieldState[float]
    true_heading_deg: FieldState[int]
    timestamp: FieldState[Union[Timestamp.Second, Timestamp.PositioningStatus]]
    vessel_name: FieldState[str]
    ship_type: FieldState[int]
    dimensions: Dimensions
    epfd: FieldState[int]
    raim: bool
    dte: bool
    assigned_flag: bool


@dataclass(frozen=True, kw_only=True)
class AidToNavigationReport:
    """Dataclass mirror of marlin.ais.AidToNavigationReport (Type 21).

    `aton_type` and the `epfd` payload are int (wire codes). `name` is
    the joined and trimmed 20 + up to 14 character name, and `label` the
    text of a name extension that starts with `@@@`; `dimensions` is
    always present (all not available for virtual AtoN and reference
    points).
    """

    mmsi: int
    aton_type: int
    name: FieldState[str]
    label: FieldState[str]
    position_accuracy: bool
    longitude_deg: FieldState[float]
    latitude_deg: FieldState[float]
    dimensions: Dimensions
    epfd: FieldState[int]
    timestamp: FieldState[Union[Timestamp.Second, Timestamp.PositioningStatus]]
    off_position: bool
    aton_status: int
    raim: bool
    virtual_aton: bool
    assigned_flag: bool


@dataclass(frozen=True, kw_only=True)
class StaticDataB24A:
    """Dataclass mirror of marlin.ais.StaticDataB24A (Type 24 Part A)."""

    mmsi: int
    vessel_name: FieldState[str]


@dataclass(frozen=True, kw_only=True)
class StaticDataB24B:
    """Dataclass mirror of marlin.ais.StaticDataB24B (Type 24 Part B).

    `extent` is the `Type24BExtent` variant mirror: dimensions, or the
    mother ship's MMSI for an auxiliary craft (MMSI `98MIDxxxx`).
    `manufacturer_id` reads the bits of `vendor_id` a second time. The
    `epfd` payload and `vdes_capabilities` are int (wire codes), and the
    `ship_type` payload is the int Table 51 code of the `ShipType`.
    """

    mmsi: int
    ship_type: FieldState[int]
    vendor_id: FieldState[str]
    manufacturer_id: ManufacturerId
    call_sign: FieldState[str]
    extent: Union[Type24BExtent.Dimensions, Type24BExtent.MothershipMmsi]
    epfd: FieldState[int]
    vdes_capabilities: int


@dataclass(frozen=True, kw_only=True)
class BaseStationReport:
    """Dataclass mirror of marlin.ais.BaseStationReport (Types 4 and 11).

    `epfd` carries the enum member's int value (the wire code).
    """

    mmsi: int
    year: FieldState[int]
    month: FieldState[int]
    day: FieldState[int]
    hour: FieldState[int]
    minute: FieldState[int]
    second: FieldState[int]
    position_accuracy: bool
    longitude_deg: FieldState[float]
    latitude_deg: FieldState[float]
    epfd: FieldState[int]
    long_range_broadcast_requested: bool
    raim: bool
    radio_status: int


@dataclass(frozen=True, kw_only=True)
class LongRangePositionReport:
    """Dataclass mirror of marlin.ais.LongRangePositionReport (Type 27).

    `navigation_status` carries the enum member's int value (the wire code).
    """

    mmsi: int
    position_accuracy: bool
    raim: bool
    navigation_status: FieldState[int]
    longitude_deg: FieldState[float]
    latitude_deg: FieldState[float]
    speed_over_ground_kn: FieldState[int]
    course_over_ground_deg: FieldState[int]
    high_position_latency: bool


@dataclass(frozen=True, kw_only=True)
class Other:
    """Dataclass mirror of marlin.ais.Other (the body of a message that is not decoded)."""

    msg_type: int
    raw_payload: bytes
    total_bits: int


# A later version can add a class.
AisMessageBody = Union[
    PositionReportA,
    StaticAndVoyageA,
    SarAircraftPositionReport,
    PositionReportB,
    ExtendedPositionReportB,
    AidToNavigationReport,
    StaticDataB24A,
    StaticDataB24B,
    BaseStationReport,
    LongRangePositionReport,
    Other,
]


@dataclass(frozen=True, kw_only=True)
class AisMessage:
    """Dataclass mirror of marlin.ais.AisMessage.

    `type_tag` is one of the `marlin.ais.TypeTag` strings. The dataclass
    checks nothing: `marlin.ais.AisMessage` raises for a message body
    that is no instance of a body class and for a type tag that the
    class of the body does not take, and this takes either.

    `corrections` mirrors the binding's, empty when the payload decoded as
    received.
    """

    is_own_ship: bool
    type_tag: TypeTag
    body: AisMessageBody
    repeat_indicator: int = 0
    corrections: Tuple[
        Union[AisCorrection.PaddedShort, AisCorrection.IgnoredTrailing], ...
    ] = ()


# ---------- type aliases ----------

# A later version can add a class.
NmeaMessage = Union[Gga, Gll, Hdg, Hdt, Rmc, Tll, Ttm, Vtg, Psxn, Prdid, Unknown]


# ---------- conversion ----------

# Modules whose classes are binding classes. A value from one of them
# that a message carries is a class with a dataclass mirror of the same
# name, an enum, or a `ShipType`.
_BINDING_MODULES = ("marlin.ais", "marlin.envelope", "marlin.field", "marlin.nmea")


def to_dataclass(msg: object) -> object:
    """Convert a marlin runtime message into its frozen dataclass mirror.

    Accepts any of:

    - Envelope: ``marlin.envelope.RawSentence``, a ``TagBlock``, or a
      ``TagBlocks``, which becomes a tuple of ``TagBlock`` dataclass
      mirrors
    - NMEA: ``Gga``, ``Gll``, ``Hdg``, ``Hdt``, ``Rmc``, ``Tll``, ``Ttm``,
      ``Vtg``, ``Psxn``, ``Prdid``, ``Unknown``
    - AIS: ``AisMessage`` (the wrapper) or any message body directly
    - A value type nested in one of those, such as ``UtcTime``,
      ``Dimensions``, ``Eta`` or ``ManufacturerId``
    - A field state: any ``marlin.field.FieldState`` variant

    Raises ``TypeError`` for anything else, enum members and a ``ShipType``
    included.
    """
    if _is_tag_block_run(msg):
        return _convert(msg)
    mirror = _mirror_of(msg)
    if mirror is None:
        raise TypeError(
            f"to_dataclass: unrecognised marlin message type {type(msg).__qualname__!r}"
        )
    return _convert(msg)


def _mirror_of(value: object) -> Optional[type]:
    """The dataclass mirror of `value`'s binding class, if any.

    A mirror is found by the binding class's qualified name: a nested
    variant class (`Type24BExtent.Dimensions`) is the dataclass of the same
    name under the namespace class of the same name here. The `FieldState`
    mirrors are flat because `FieldState` is the union alias, so a name
    the path does not resolve is looked up bare (`Value`).
    """
    binding_class = type(value)
    if binding_class.__module__ not in _BINDING_MODULES:
        return None
    mirror = _resolve(binding_class.__qualname__.split("."))
    if mirror is None:
        mirror = globals().get(binding_class.__name__)
    if isinstance(mirror, type) and is_dataclass(mirror):
        return mirror
    return None


def _is_tag_block_run(value: object) -> TypeGuard[Iterable[object]]:
    """Whether `value` is a `marlin.envelope.TagBlocks`, the one binding
    class that is a sequence: it becomes a tuple of `TagBlock` dataclass
    mirrors."""
    binding_class = type(value)
    return (
        binding_class.__module__ == "marlin.envelope"
        and binding_class.__qualname__ == "TagBlocks"
    )


def _resolve(path: list[str]) -> object:
    """Walk `path` from this module's globals through class attributes."""
    head, *rest = path
    node: object = globals().get(head)
    for name in rest:
        if not isinstance(node, type):
            return None
        node = vars(node).get(name)
    return node


def _convert(value: object) -> object:
    """Convert one value, descending into nested binding classes.

    A binding class becomes its dataclass mirror, field by field. A TAG
    block run becomes a tuple of `TagBlock` dataclass mirrors. Any other
    value from a binding module is an enum or a `ShipType` and becomes its
    integer: the member's value, or the Table 51 code. A tuple is
    converted item by item. Everything else (``None``, numbers, ``str``,
    ``bytes``) passes through.
    """
    if _is_tag_block_run(value):
        return tuple(_convert(tag_block) for tag_block in value)
    mirror = _mirror_of(value)
    if mirror is not None:
        return mirror(
            **{f.name: _convert(getattr(value, f.name)) for f in fields(mirror)}
        )
    if type(value).__module__ in _BINDING_MODULES:
        if not isinstance(value, SupportsInt):
            raise TypeError(
                f"to_dataclass: {type(value).__qualname__!r} has no dataclass mirror"
                " and does not convert to an int"
            )
        return int(value)
    if isinstance(value, tuple):
        return tuple(_convert(item) for item in value)
    return value


__all__ = [
    "AidToNavigationReport",
    "AisCorrection",
    "AisMessage",
    "AisMessageBody",
    "AtLeast",
    "BaseStationReport",
    "Dimensions",
    "Eta",
    "ExtendedPositionReportB",
    "FieldState",
    "Gga",
    "Gll",
    "Hdg",
    "Hdt",
    "Invalid",
    "LongRangePositionReport",
    "ManufacturerId",
    "NmeaMessage",
    "NotAvailable",
    "Other",
    "PositionReportA",
    "PositionReportB",
    "Prdid",
    "PrdidPitchRollHeading",
    "PrdidRaw",
    "PrdidRollPitchHeading",
    "Psxn",
    "RateOfTurn",
    "RawSentence",
    "Rmc",
    "SarAircraftPositionReport",
    "SenderError",
    "StaticAndVoyageA",
    "StaticDataB24A",
    "StaticDataB24B",
    "TagBlock",
    "Timestamp",
    "Tll",
    "Ttm",
    "Type24BExtent",
    "Unknown",
    "UtcDate",
    "UtcTime",
    "Value",
    "Vtg",
    "to_dataclass",
]
