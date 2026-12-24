"""Type stubs for marlin.ais — typed AIS decoders + reassembly.

Every message property the wire can leave without a value is a
`marlin.field.FieldState`. Such a property returns `FieldState[T]` only; the
constructor accepts `FieldState[T] | T | None` and coerces a bare value to
`FieldState.Value` and `None` to `FieldState.NotAvailable()`, which is also
the keyword default. The constructor of a body class and of `AisMessage`
takes its arguments by keyword only; `Dimensions`, `Eta`, `ManufacturerId`,
`ShipType` and the variant classes also take theirs in position.
`RateOfTurn`, `Timestamp` and `Type24BExtent` are sum types with one nested
variant class each per Rust variant (ADR-0009).
`ShortPayload` and `AisCorrection`, the payload length policy and the
report of what it did, are sum types too (ADR-0035).
"""

from __future__ import annotations

from collections.abc import Sequence
from collections.abc import Iterator
from types import TracebackType
from typing import Literal, Union, final

from typing_extensions import Self, TypeAlias, disjoint_base

from .. import MarlinError
from ..envelope import ChecksumPolicy, DiscardCause, DiscardedGroup, TagBlocks
from ..field import FieldState

class AisError(MarlinError):
    """A sentence could not be decoded as an AIS message. Raised by an
    `AisParser`: the sentence is not an AIS sentence (it does not begin
    with `!`, or its sentence type is not `VDM` or `VDO`), the fields
    around its payload are malformed, the payload has a character outside
    the armor alphabet, the fill-bits count is above 5, or the payload
    length is outside the layout of its message type.

    An envelope failure is an `AisError` too, with the `EnvelopeError` as
    its `__cause__`.

    `variant` names the fault: `"envelope"`, `"not_an_ais_sentence"`,
    `"malformed_wrapper"`, `"invalid_armor_char"`, `"invalid_fill_bits"`,
    `"payload_too_short"`, `"payload_below_floor"`,
    `"payload_above_ceiling"`, `"reassembly_out_of_order"`,
    `"reassembly_discarded"` or `"group_discarded"`.

    `"payload_below_floor"` sets `msg_type`, `total_bits` and
    `floor_bits`, and `"payload_above_ceiling"` sets `msg_type`,
    `total_bits` and `ceiling_bits`. An attribute that does not apply is
    `None`.

    `ReassemblyError` and `GroupDiscardedError` are its subclasses, so
    catching it catches them."""

    variant: Literal[
        "envelope",
        "not_an_ais_sentence",
        "malformed_wrapper",
        "invalid_armor_char",
        "invalid_fill_bits",
        "payload_too_short",
        "payload_below_floor",
        "payload_above_ceiling",
        "reassembly_out_of_order",
        "reassembly_discarded",
        "group_discarded",
    ]
    msg_type: int | None
    total_bits: int | None
    floor_bits: int | None
    ceiling_bits: int | None

class ReassemblyError(AisError):
    """Reassembly could not place a fragment, or discarded a partial before
    it completed. Raised by an `AisParser`: as this class for a fragment
    out of order, and as a `PartialDiscardedError`, its subclass, once for
    each partial the reassembler discards. Catching it catches both.

    A fragment out of order that finds a partial open on its channel and
    sequential id raises twice, for the fragment and for the partial it
    discards.

    It is no `GroupDiscardedError`: that one is for a TAG block group,
    which links lines."""

    variant: Literal["reassembly_out_of_order", "reassembly_discarded"]  # pyright: ignore[reportIncompatibleVariableOverride]
class PartialDiscardedError(ReassemblyError):
    """The reassembler discarded a partial before it completed, and none of
    its fragments was decoded. Raised by an `AisParser`, once for each
    partial it discards.

    `partial` is the discard record, a `DiscardedPartial`: its `cause`,
    how many fragments the partial held, its channel and its sequential
    id. The message names the cause and the count too.

    It speaks for the partial alone: a fragment out of order raises a
    `ReassemblyError` of its own.

    One that the bindings raise cannot be pickled: its `partial` is a
    `DiscardedPartial`, and no binding class pickles."""

    variant: Literal["reassembly_discarded"]  # pyright: ignore[reportIncompatibleVariableOverride]
    partial: DiscardedPartial

class GroupDiscardedError(AisError):
    """An open TAG block group was discarded before it completed, and none
    of its lines was decoded. Raised by `AisParser.next_tagged_message`
    and `AisParser.tagged(strict=True)`, once for each group the parser
    discards.

    `group` is the discard record, a `marlin.envelope.DiscardedGroup`: its
    `cause`, its group code and the lines the group held.

    It is no `ReassemblyError`: reassembly joins the fragments of a
    message, and a TAG block group links lines.

    One that the bindings raise cannot be pickled: its `group` is a
    `marlin.envelope.DiscardedGroup`, and no binding class pickles."""

    variant: Literal["group_discarded"]  # pyright: ignore[reportIncompatibleVariableOverride]
    group: DiscardedGroup

@final
class NavStatus:
    """Navigation status of a Class A position report. The int values are
    the 4-bit wire codes 0 to 8, 11, 12 and 14.

    Code 15 (not defined) decodes to `FieldState.NotAvailable()` and the
    reserved codes 9, 10 and 13 to `FieldState.Invalid(code)` on the
    message, so neither is a member here.
    """

    UNDERWAY: NavStatus
    AT_ANCHOR: NavStatus
    NOT_UNDER_COMMAND: NavStatus
    RESTRICTED_MANOEUVRABILITY: NavStatus
    CONSTRAINED_BY_DRAUGHT: NavStatus
    MOORED: NavStatus
    AGROUND: NavStatus
    ENGAGED_IN_FISHING: NavStatus
    UNDERWAY_SAILING: NavStatus
    TOWING_ASTERN: NavStatus
    PUSHING_AHEAD_OR_TOWING_ALONGSIDE: NavStatus
    AIS_SART_ACTIVE: NavStatus
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class ManoeuvreIndicator:
    """Special manoeuvre indicator of a Class A position report. The int
    values are the 2-bit wire codes 1 and 2.

    Code 0 decodes to `FieldState.NotAvailable()` and the reserved code 3 to
    `FieldState.Invalid(3)` on the message, so neither is a member here.
    """

    NO_SPECIAL: ManoeuvreIndicator
    SPECIAL: ManoeuvreIndicator
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TurnDirection:
    """Direction of turn when a Type 1/2/3 report carries the "turning
    right/left at more than 5° per 30 s, no turn indicator" status. Carried
    by `RateOfTurn.NoIndicator(direction)`.

    The int values (`RIGHT = 0`, `LEFT = 1`) are enum discriminants, not
    wire codes: on the wire the statuses are the raw rate-of-turn bytes
    `+127` and `−127`.
    """

    RIGHT: TurnDirection
    LEFT: TurnDirection
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PositioningStatus:
    """Status of the positioning system when a report's timestamp field
    carries a status instead of a second. Carried by
    `Timestamp.PositioningStatus(status)`. The int values are the 6-bit
    timestamp wire codes 61, 62 and 63."""

    MANUAL_INPUT: PositioningStatus
    DEAD_RECKONING: PositioningStatus
    INOPERATIVE: PositioningStatus
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AltitudeSensor:
    """Source of a SAR aircraft's reported altitude (Type 9, ITU-R M.1371-6
    Table 57 bit 134). The int values are the wire codes: `GNSS = 0`,
    `BAROMETRIC = 1`."""

    GNSS: AltitudeSensor
    BAROMETRIC: AltitudeSensor
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TransmitPower:
    """Transmit power of a station: one bit of Types 1 to 3 and of Type 18,
    which edition 6 of ITU-R M.1371 took from the spare bits. The int values
    are the wire codes: `HIGH = 0`, `LOW = 1`. A station built to an earlier
    edition sends 0 and reads as `HIGH`, whatever its power."""

    HIGH: TransmitPower
    LOW: TransmitPower
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class VdesCapabilities:
    """Which parts of the VHF data exchange system (VDES, ITU-R M.2092) a
    station declares it supports beyond AIS: the last two bits of Type 24
    Part B, which edition 6 of ITU-R M.1371 took from the spare bits. The
    int values are the wire codes 0 to 3, each adding one part to the code
    before it. A station built to an earlier edition sends 0 and reads as
    `AIS_ONLY`."""

    AIS_ONLY: VdesCapabilities
    ASM: VdesCapabilities
    ASM_VDE_TER: VdesCapabilities
    ASM_VDE_TER_VDE_SAT: VdesCapabilities
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AtonType:
    """Type of aid to navigation (Type 21, ITU-R M.1371-6 Table 72). The int
    values are the 5-bit wire codes 0 to 31; codes 5 to 19 are fixed AtoN,
    20 to 31 floating AtoN, 0 to 4 neither."""

    NOT_SPECIFIED: AtonType
    REFERENCE_POINT: AtonType
    RACON_OR_MATON: AtonType
    FIXED_STRUCTURE: AtonType
    EMERGENCY_WRECK_MARKING_BUOY: AtonType
    LIGHT_WITHOUT_SECTORS: AtonType
    LIGHT_WITH_SECTORS: AtonType
    LEADING_LIGHT_FRONT: AtonType
    LEADING_LIGHT_REAR: AtonType
    BEACON_CARDINAL_NORTH: AtonType
    BEACON_CARDINAL_EAST: AtonType
    BEACON_CARDINAL_SOUTH: AtonType
    BEACON_CARDINAL_WEST: AtonType
    BEACON_PORT_HAND: AtonType
    BEACON_STARBOARD_HAND: AtonType
    BEACON_PREFERRED_CHANNEL_PORT_HAND: AtonType
    BEACON_PREFERRED_CHANNEL_STARBOARD_HAND: AtonType
    BEACON_ISOLATED_DANGER: AtonType
    BEACON_SAFE_WATER: AtonType
    BEACON_SPECIAL_MARK: AtonType
    CARDINAL_MARK_NORTH: AtonType
    CARDINAL_MARK_EAST: AtonType
    CARDINAL_MARK_SOUTH: AtonType
    CARDINAL_MARK_WEST: AtonType
    PORT_HAND_MARK: AtonType
    STARBOARD_HAND_MARK: AtonType
    PREFERRED_CHANNEL_PORT_HAND: AtonType
    PREFERRED_CHANNEL_STARBOARD_HAND: AtonType
    ISOLATED_DANGER: AtonType
    SAFE_WATER: AtonType
    SPECIAL_MARK: AtonType
    LIGHT_VESSEL: AtonType
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class EpfdType:
    """Electronic Position-Fixing Device type. The int values are the 4-bit
    wire codes 1 to 9 and 12 to 15, read against edition 6 of ITU-R M.1371
    for every station.

    Code 0 decodes to `FieldState.NotAvailable()` and the reserved codes 10
    and 11 to `FieldState.Invalid(code)` on the message, so neither is a
    member here.
    """

    GPS: EpfdType
    GLONASS: EpfdType
    COMBINED_GNSS: EpfdType
    LORAN: EpfdType
    CHAYKA: EpfdType
    INTEGRATED_NAVIGATION: EpfdType
    SURVEYED: EpfdType
    GALILEO: EpfdType
    BDS: EpfdType
    INTEGRATED_PNT: EpfdType
    INERTIAL_NAVIGATION: EpfdType
    TERRESTRIAL_RADIO_NAVIGATION: EpfdType
    INTERNAL_GNSS: EpfdType
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AisVersion:
    ITU1371V1: AisVersion
    ITU1371V3: AisVersion
    ITU1371V5: AisVersion
    ITU1371V6: AisVersion
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class ShipCategory:
    """Ship category of a ship type: what the ship is, or what it is engaged
    in, per ITU-R M.1371-6 Table 51. The int value is the lowest Table 51
    code of the ship category, so `TANKER` is 80 for the codes 80 to 89,
    `SPECIAL_PURPOSE` is 1 for the codes 1 to 9 and `LOCAL_VESSEL` is 56 for
    the codes 56 and 57.

    Read from `ShipType.category`.
    """

    SPECIAL_PURPOSE: ShipCategory
    SUPPORT: ShipCategory
    WING_IN_GROUND: ShipCategory
    FISHING: ShipCategory
    TOWING: ShipCategory
    TOWING_LARGE: ShipCategory
    DREDGING: ShipCategory
    DIVING: ShipCategory
    MILITARY: ShipCategory
    SAILING: ShipCategory
    PLEASURE_CRAFT: ShipCategory
    TRAWLER: ShipCategory
    PATROL_VESSEL: ShipCategory
    HIGH_SPEED_CRAFT: ShipCategory
    PILOT_VESSEL: ShipCategory
    SEARCH_AND_RESCUE: ShipCategory
    TUG: ShipCategory
    PORT_TENDER: ShipCategory
    ANTI_POLLUTION: ShipCategory
    LAW_ENFORCEMENT: ShipCategory
    LOCAL_VESSEL: ShipCategory
    MEDICAL_TRANSPORT: ShipCategory
    NON_COMBATANT: ShipCategory
    PASSENGER: ShipCategory
    CARGO: ShipCategory
    TANKER: ShipCategory
    OTHER: ShipCategory
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class HazardCategory:
    """IMO hazard or pollutant category of what a ship carries. The int
    value is the second digit of the ITU-R M.1371-6 Table 51 code, 1 to 4.

    Read from `ShipType.hazard`, which is `None` when the ship type states
    no hazard category.
    """

    X: HazardCategory
    Y: HazardCategory
    Z: HazardCategory
    OS: HazardCategory
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class ShipSubtype:
    """Ship subtype of a ship type: what the ship is within its ship
    category, such as an ice breaker among special purpose ships or a
    container ship among cargo ships. The int value is the ITU-R M.1371-6
    Table 51 code that names the ship subtype.

    Read from `ShipType.subtype`, which is `None` when the ship type states
    no ship subtype.
    """

    RESEARCH_VESSEL: ShipSubtype
    TRAINING_VESSEL: ShipSubtype
    GOVERNMENT_SHIP: ShipSubtype
    ICE_BREAKER: ShipSubtype
    BUOY_TENDER: ShipSubtype
    CABLE_LAYER: ShipSubtype
    PIPE_LAYER: ShipSubtype
    FPSO: ShipSubtype
    FISH_FACTORY_SHIP: ShipSubtype
    FISH_FARM_SUPPORT_VESSEL: ShipSubtype
    OFFSHORE_SUPPORT_VESSEL: ShipSubtype
    CONSTRUCTION_VESSEL: ShipSubtype
    CREW_BOAT: ShipSubtype
    HIGH_SPEED_PASSENGER_CRAFT: ShipSubtype
    HIGH_SPEED_RO_RO_SHIP: ShipSubtype
    CRUISE_SHIP: ShipSubtype
    FERRY: ShipSubtype
    EXCURSION_SHIP: ShipSubtype
    BULK_CARRIER: ShipSubtype
    CONTAINER_SHIP: ShipSubtype
    RO_RO_CARRIER: ShipSubtype
    LANDING_CRAFT: ShipSubtype
    NON_HAZARDOUS_CARRIER: ShipSubtype
    TUG_AND_TANK_BARGE: ShipSubtype
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class ShipType:
    """Ship type of a Type 5, 19 or 24 Part B report: an ITU-R M.1371-6
    Table 51 code, 1 to 99.

    `ShipType(code)` raises `ValueError` for any other code: on a message
    the code 0 is `FieldState.NotAvailable()` and the codes 100 to 255 are
    `FieldState.Invalid(code)`. `category` is the `ShipCategory`. `hazard`
    is the `HazardCategory` and `subtype` the `ShipSubtype`, each `None`
    when the code states none; no code states both. A code the table
    reserves keeps the ship category of its group: `ShipType(87)` is a
    tanker with `hazard` and `subtype` `None`. `int(ship_type)` is the code.
    """

    def __new__(cls, code: int) -> ShipType: ...
    @property
    def code(self) -> int: ...
    @property
    def category(self) -> ShipCategory: ...
    @property
    def hazard(self) -> HazardCategory | None: ...
    @property
    def subtype(self) -> ShipSubtype | None: ...
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Dimensions:
    """Extent of a station from its position-reference point, in metres.
    Each of the four properties is a `marlin.field.FieldState[int]`: the
    wire code `0` is `FieldState.NotAvailable()` and the field maximum
    (511 m to bow or stern, 63 m to port or starboard) is the over-range bound
    `FieldState.AtLeast(511)` / `FieldState.AtLeast(63)`.

    The constructor accepts `FieldState[int] | int | None` per argument,
    coerces a bare value to `FieldState.Value` and `None` to
    `FieldState.NotAvailable()`, and defaults every argument to
    `FieldState.NotAvailable()`.
    """

    def __new__(
        cls,
        to_bow_m: FieldState[int] | int | None = None,
        to_stern_m: FieldState[int] | int | None = None,
        to_port_m: FieldState[int] | int | None = None,
        to_starboard_m: FieldState[int] | int | None = None,
    ) -> Dimensions: ...
    @property
    def to_bow_m(self) -> FieldState[int]: ...
    @property
    def to_stern_m(self) -> FieldState[int]: ...
    @property
    def to_port_m(self) -> FieldState[int]: ...
    @property
    def to_starboard_m(self) -> FieldState[int]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Eta:
    """Estimated time of arrival of a Type 5 report. Each of the four
    properties is a `marlin.field.FieldState[int]` with its own
    not-available code (month `0`, day `0`, hour `24`, minute `60`); a code
    the standard leaves undefined (month `13` to `15`, hour `25` to `31`,
    minute `61` to `63`) is `FieldState.Invalid(code)`.

    The constructor accepts `FieldState[int] | int | None` per argument,
    coerces a bare value to `FieldState.Value` and `None` to
    `FieldState.NotAvailable()`, and defaults every argument to
    `FieldState.NotAvailable()`.
    """

    def __new__(
        cls,
        month: FieldState[int] | int | None = None,
        day: FieldState[int] | int | None = None,
        hour: FieldState[int] | int | None = None,
        minute: FieldState[int] | int | None = None,
    ) -> Eta: ...
    @property
    def month(self) -> FieldState[int]: ...
    @property
    def day(self) -> FieldState[int]: ...
    @property
    def hour(self) -> FieldState[int]: ...
    @property
    def minute(self) -> FieldState[int]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class ManufacturerId:
    """Manufacturer ID of a Type 24 Part B: the 42-bit identification field
    as edition 4 of ITU-R M.1371 and later define it. `mnemonic_code` is a
    `marlin.field.FieldState[str]` of up to three characters, not available
    on all-padding. `unit_model_code` (1 to 15) and `unit_serial_number` are
    `FieldState[int]`, each not available on `0`.

    `StaticDataB24B.vendor_id` reads the same bits as the seven characters
    of text that a station of edition 2 or 3 sends. From such a station the
    model code and the serial number here are the bits of its last four
    characters, and nothing in the message says which reading the station
    meant.

    The constructor accepts `FieldState[T] | T | None` per argument,
    coerces a bare value to `FieldState.Value` and `None` to
    `FieldState.NotAvailable()`, and defaults every argument to
    `FieldState.NotAvailable()`.
    """

    def __new__(
        cls,
        mnemonic_code: FieldState[str] | str | None = None,
        unit_model_code: FieldState[int] | int | None = None,
        unit_serial_number: FieldState[int] | int | None = None,
    ) -> ManufacturerId: ...
    @property
    def mnemonic_code(self) -> FieldState[str]: ...
    @property
    def unit_model_code(self) -> FieldState[int]: ...
    @property
    def unit_serial_number(self) -> FieldState[int]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# The three sum types below are not `@final`: their variant classes derive
# from them. `@disjoint_base` is what stubtest requires of a PyO3 base.
@disjoint_base
class RateOfTurn:
    """Rate of turn of a Class A position report, carried as
    `PositionReportA.rate_of_turn: FieldState[RateOfTurn]`.

    Not instantiable. One of two variant classes:
    `RateOfTurn.DegPerMin(deg_per_min)`, a measured rate in degrees per
    minute, starboard positive; or `RateOfTurn.NoIndicator(direction)`, the
    raw ±127 status "turning right/left at more than 5° per 30 s, no turn
    indicator", a value of this field and not a field state. Construct a
    variant class, and read one with `isinstance` or `match` on the variant
    class.
    """

    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...

    @final
    class DegPerMin(RateOfTurn):
        """A measured rate in degrees per minute, starboard positive."""

        __match_args__ = ("deg_per_min",)
        def __new__(cls, deg_per_min: float) -> Self: ...
        @property
        def deg_per_min(self) -> float: ...

    @final
    class NoIndicator(RateOfTurn):
        """Wire codes ±127: turning at more than 5° per 30 s, no turn
        indicator; only the direction is known. A value of the field, not
        a field state."""

        __match_args__ = ("direction",)
        def __new__(cls, direction: TurnDirection) -> Self: ...
        @property
        def direction(self) -> TurnDirection: ...

@disjoint_base
class Timestamp:
    """The timestamp field of a position report, carried as
    `timestamp: FieldState[Timestamp]` on Types 1/2/3, 9, 18, 19 and 21.

    Not instantiable. One of two variant classes:
    `Timestamp.Second(second)`, the UTC second of the position fix (0 to
    59); or `Timestamp.PositioningStatus(status)`, the wire codes 61 to 63
    that report the positioning system's status instead of a second, a value
    of this field and not a field state. The code 60 is
    `FieldState.NotAvailable()` on the message. Construct a variant class,
    and read one with `isinstance` or `match` on the variant class.
    """

    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...

    @final
    class Second(Timestamp):
        """The UTC second within the minute of the position fix, 0 to 59."""

        __match_args__ = ("second",)
        def __new__(cls, second: int) -> Self: ...
        @property
        def second(self) -> int: ...

    @final
    class PositioningStatus(Timestamp):
        """Wire codes 61 to 63: the positioning system reports a status
        instead of a second. A value of the field, not a field state."""

        __match_args__ = ("status",)
        def __new__(cls, status: PositioningStatus) -> Self: ...
        @property
        def status(self) -> PositioningStatus: ...

@disjoint_base
class Type24BExtent:
    """What the 30-bit extent field of a Type 24 Part B holds, carried as
    `StaticDataB24B.extent`.

    Not instantiable. One of two variant classes, decided by the MMSI
    prefix: `Type24BExtent.Dimensions(dimensions)` for every ordinary MMSI,
    or `Type24BExtent.MothershipMmsi(mmsi)` for an auxiliary craft
    (`98MIDxxxx`), whose 30 bits hold the mother ship's MMSI instead. A
    plain field: the wire cannot leave it without a value. Construct a
    variant class, and read one with `isinstance` or `match` on the variant
    class.
    """

    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...

    @final
    class Dimensions(Type24BExtent):
        """Dimensions A/B/C/D, for every MMSI that is not an auxiliary
        craft."""

        __match_args__ = ("dimensions",)
        def __new__(cls, dimensions: Dimensions) -> Self: ...
        @property
        def dimensions(self) -> Dimensions: ...

    @final
    class MothershipMmsi(Type24BExtent):
        """MMSI of the mother ship, for an auxiliary-craft MMSI."""

        __match_args__ = ("mmsi",)
        def __new__(cls, mmsi: int) -> Self: ...
        @property
        def mmsi(self) -> int: ...

@final
class PositionReportA:
    """Class A position report (Types 1, 2 and 3). The message-type
    distinction is preserved as `AisMessage.type_tag`, not here.

    Every property the wire can leave without a value is a
    `marlin.field.FieldState`; the one-bit flags, `mmsi`, `transmit_power`
    and `radio_status` are plain. `rate_of_turn` and `timestamp` carry the
    sum types `RateOfTurn` and `Timestamp`, and `speed_over_ground_kn` is
    `FieldState.AtLeast(102.2)` on the over-range code. The constructor
    accepts `FieldState[T] | T | None` for the keyword of each field-state
    property, coerces a bare value to `FieldState.Value` and `None` to
    `FieldState.NotAvailable()`, and defaults every such keyword to
    `FieldState.NotAvailable()`; `transmit_power` defaults to
    `TransmitPower.HIGH`, the wire code 0.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        navigation_status: FieldState[NavStatus] | NavStatus | None = None,
        rate_of_turn: FieldState[RateOfTurn] | RateOfTurn | None = None,
        speed_over_ground_kn: FieldState[float] | float | None = None,
        position_accuracy: bool = False,
        longitude_deg: FieldState[float] | float | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        course_over_ground_deg: FieldState[float] | float | None = None,
        true_heading_deg: FieldState[int] | int | None = None,
        timestamp: FieldState[Timestamp] | Timestamp | None = None,
        special_manoeuvre: FieldState[ManoeuvreIndicator] | ManoeuvreIndicator | None = None,
        transmit_power: TransmitPower = ...,
        raim: bool = False,
        radio_status: int = 0,
    ) -> PositionReportA: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def navigation_status(self) -> FieldState[NavStatus]: ...
    @property
    def rate_of_turn(self) -> FieldState[RateOfTurn]: ...
    @property
    def speed_over_ground_kn(self) -> FieldState[float]: ...
    @property
    def position_accuracy(self) -> bool: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def course_over_ground_deg(self) -> FieldState[float]: ...
    @property
    def true_heading_deg(self) -> FieldState[int]: ...
    @property
    def timestamp(self) -> FieldState[Timestamp]: ...
    @property
    def special_manoeuvre(self) -> FieldState[ManoeuvreIndicator]: ...
    @property
    def transmit_power(self) -> TransmitPower: ...
    @property
    def raim(self) -> bool: ...
    @property
    def radio_status(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class StaticAndVoyageA:
    """Class A static and voyage data (Type 5).

    Every property the wire can leave without a value is a
    `marlin.field.FieldState`, `dte` included: a 420- or 422-bit payload
    ends before the DTE bit, so `dte` is `FieldState.NotAvailable()` there.
    `draught_m` is `FieldState.AtLeast(25.5)` on the over-range code.
    Every property of `dimensions` and of `eta` is a field state. The
    constructor accepts `FieldState[T] | T | None` for the keyword of each
    field-state property and defaults every such keyword to
    `FieldState.NotAvailable()`; `dimensions` and `eta` default to all
    properties not available, and `ais_version` to `AisVersion.ITU1371V1`,
    the wire code 0.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        ais_version: AisVersion = ...,
        imo_number: FieldState[int] | int | None = None,
        call_sign: FieldState[str] | str | None = None,
        vessel_name: FieldState[str] | str | None = None,
        ship_type: FieldState[ShipType] | ShipType | None = None,
        dimensions: Dimensions | None = None,
        epfd: FieldState[EpfdType] | EpfdType | None = None,
        eta: Eta | None = None,
        draught_m: FieldState[float] | float | None = None,
        destination: FieldState[str] | str | None = None,
        dte: FieldState[bool] | bool | None = None,
    ) -> StaticAndVoyageA: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def ais_version(self) -> AisVersion: ...
    @property
    def imo_number(self) -> FieldState[int]: ...
    @property
    def call_sign(self) -> FieldState[str]: ...
    @property
    def vessel_name(self) -> FieldState[str]: ...
    @property
    def ship_type(self) -> FieldState[ShipType]: ...
    @property
    def dimensions(self) -> Dimensions: ...
    @property
    def epfd(self) -> FieldState[EpfdType]: ...
    @property
    def eta(self) -> Eta: ...
    @property
    def draught_m(self) -> FieldState[float]: ...
    @property
    def destination(self) -> FieldState[str]: ...
    @property
    def dte(self) -> FieldState[bool]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class SarAircraftPositionReport:
    """Standard SAR aircraft position report (Type 9).

    `altitude_m` and `speed_over_ground_kn` are `FieldState[int]` in whole
    metres / whole knots (not 0.1 kn as on the vessel reports): the codes
    4095 / 1023 are `FieldState.NotAvailable()` and the over-range codes
    4094 / 1022 are `FieldState.AtLeast(4094)` / `FieldState.AtLeast(1022)`.
    No heading, rate of turn or navigational status exists on Type 9. `dte`
    is a plain `bool`: the 168-bit floor covers the bit. The constructor
    accepts `FieldState[T] | T | None` for the keyword of each field-state
    property and defaults every such keyword to `FieldState.NotAvailable()`;
    `altitude_sensor` defaults to `AltitudeSensor.GNSS`, the wire code 0.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        altitude_m: FieldState[int] | int | None = None,
        speed_over_ground_kn: FieldState[int] | int | None = None,
        position_accuracy: bool = False,
        longitude_deg: FieldState[float] | float | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        course_over_ground_deg: FieldState[float] | float | None = None,
        timestamp: FieldState[Timestamp] | Timestamp | None = None,
        altitude_sensor: AltitudeSensor = ...,
        dte: bool = False,
        assigned_flag: bool = False,
        raim: bool = False,
        radio_status: int = 0,
    ) -> SarAircraftPositionReport: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def altitude_m(self) -> FieldState[int]: ...
    @property
    def speed_over_ground_kn(self) -> FieldState[int]: ...
    @property
    def position_accuracy(self) -> bool: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def course_over_ground_deg(self) -> FieldState[float]: ...
    @property
    def timestamp(self) -> FieldState[Timestamp]: ...
    @property
    def altitude_sensor(self) -> AltitudeSensor: ...
    @property
    def dte(self) -> bool: ...
    @property
    def assigned_flag(self) -> bool: ...
    @property
    def raim(self) -> bool: ...
    @property
    def radio_status(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PositionReportB:
    """Class B CS position report (Type 18).

    The position, speed, course, heading and timestamp properties are
    `marlin.field.FieldState`s as on `PositionReportA`; `transmit_power` and
    the Class B capability flags are plain. The constructor accepts
    `FieldState[T] | T | None` for the keyword of each field-state property
    and defaults every such keyword to `FieldState.NotAvailable()`;
    `transmit_power` defaults to `TransmitPower.HIGH`, the wire code 0.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        speed_over_ground_kn: FieldState[float] | float | None = None,
        position_accuracy: bool = False,
        longitude_deg: FieldState[float] | float | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        course_over_ground_deg: FieldState[float] | float | None = None,
        true_heading_deg: FieldState[int] | int | None = None,
        timestamp: FieldState[Timestamp] | Timestamp | None = None,
        transmit_power: TransmitPower = ...,
        class_b_cs_flag: bool = False,
        class_b_display_flag: bool = False,
        class_b_dsc_flag: bool = False,
        class_b_band_flag: bool = False,
        class_b_message22_flag: bool = False,
        assigned_flag: bool = False,
        raim: bool = False,
        radio_status: int = 0,
    ) -> PositionReportB: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def speed_over_ground_kn(self) -> FieldState[float]: ...
    @property
    def position_accuracy(self) -> bool: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def course_over_ground_deg(self) -> FieldState[float]: ...
    @property
    def true_heading_deg(self) -> FieldState[int]: ...
    @property
    def timestamp(self) -> FieldState[Timestamp]: ...
    @property
    def transmit_power(self) -> TransmitPower: ...
    @property
    def class_b_cs_flag(self) -> bool: ...
    @property
    def class_b_display_flag(self) -> bool: ...
    @property
    def class_b_dsc_flag(self) -> bool: ...
    @property
    def class_b_band_flag(self) -> bool: ...
    @property
    def class_b_message22_flag(self) -> bool: ...
    @property
    def assigned_flag(self) -> bool: ...
    @property
    def raim(self) -> bool: ...
    @property
    def radio_status(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class ExtendedPositionReportB:
    """Class B extended position report (Type 19).

    The Type 18 position properties plus the Type 5 static tail
    (`vessel_name`, `ship_type`, `dimensions`, `epfd`), each a
    `marlin.field.FieldState` where the wire can leave it without a value.
    `dte` is a plain `bool`: the 312-bit floor covers the bit. The
    constructor accepts `FieldState[T] | T | None` for the keyword of each
    field-state property and defaults every such keyword to
    `FieldState.NotAvailable()`; `dimensions` defaults to all properties not
    available.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        speed_over_ground_kn: FieldState[float] | float | None = None,
        position_accuracy: bool = False,
        longitude_deg: FieldState[float] | float | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        course_over_ground_deg: FieldState[float] | float | None = None,
        true_heading_deg: FieldState[int] | int | None = None,
        timestamp: FieldState[Timestamp] | Timestamp | None = None,
        vessel_name: FieldState[str] | str | None = None,
        ship_type: FieldState[ShipType] | ShipType | None = None,
        dimensions: Dimensions | None = None,
        epfd: FieldState[EpfdType] | EpfdType | None = None,
        raim: bool = False,
        dte: bool = False,
        assigned_flag: bool = False,
    ) -> ExtendedPositionReportB: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def speed_over_ground_kn(self) -> FieldState[float]: ...
    @property
    def position_accuracy(self) -> bool: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def course_over_ground_deg(self) -> FieldState[float]: ...
    @property
    def true_heading_deg(self) -> FieldState[int]: ...
    @property
    def timestamp(self) -> FieldState[Timestamp]: ...
    @property
    def vessel_name(self) -> FieldState[str]: ...
    @property
    def ship_type(self) -> FieldState[ShipType]: ...
    @property
    def dimensions(self) -> Dimensions: ...
    @property
    def epfd(self) -> FieldState[EpfdType]: ...
    @property
    def raim(self) -> bool: ...
    @property
    def dte(self) -> bool: ...
    @property
    def assigned_flag(self) -> bool: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AidToNavigationReport:
    """Aid-to-navigation report (Type 21).

    `name` is the 20-character name joined with the optional extension (up
    to 14 more characters) and trimmed of trailing `@` / spaces; the `@`
    padding of a shorter name is dropped before the name extension is
    appended; all padding is `FieldState.NotAvailable()`. A name extension
    that starts with `@@@` is the `label`, the text to show in place of the
    name, and `name` is then the 20-character name alone. Every property of
    `dimensions` is a field state, and all are not available for virtual
    AtoN and reference points; `aton_status` is the plain 8-bit field. The
    constructor accepts `FieldState[T] | T | None` for the keyword of each
    field-state property and defaults every such keyword to
    `FieldState.NotAvailable()`; `dimensions` defaults to all properties not
    available. `aton_type` defaults to `AtonType.NOT_SPECIFIED`, the wire
    code 0.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        aton_type: AtonType = ...,
        name: FieldState[str] | str | None = None,
        label: FieldState[str] | str | None = None,
        position_accuracy: bool = False,
        longitude_deg: FieldState[float] | float | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        dimensions: Dimensions | None = None,
        epfd: FieldState[EpfdType] | EpfdType | None = None,
        timestamp: FieldState[Timestamp] | Timestamp | None = None,
        off_position: bool = False,
        aton_status: int = 0,
        raim: bool = False,
        virtual_aton: bool = False,
        assigned_flag: bool = False,
    ) -> AidToNavigationReport: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def aton_type(self) -> AtonType: ...
    @property
    def name(self) -> FieldState[str]: ...
    @property
    def label(self) -> FieldState[str]: ...
    @property
    def position_accuracy(self) -> bool: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def dimensions(self) -> Dimensions: ...
    @property
    def epfd(self) -> FieldState[EpfdType]: ...
    @property
    def timestamp(self) -> FieldState[Timestamp]: ...
    @property
    def off_position(self) -> bool: ...
    @property
    def aton_status(self) -> int: ...
    @property
    def raim(self) -> bool: ...
    @property
    def virtual_aton(self) -> bool: ...
    @property
    def assigned_flag(self) -> bool: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class StaticDataB24A:
    def __new__(
        cls,
        *,
        mmsi: int = 0,
        vessel_name: FieldState[str] | str | None = None,
    ) -> StaticDataB24A: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def vessel_name(self) -> FieldState[str]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class StaticDataB24B:
    """Class B static data Part B (Type 24 Part B).

    `extent` is a `Type24BExtent`: `Type24BExtent.Dimensions(dimensions)`
    for every ordinary MMSI, `Type24BExtent.MothershipMmsi(mmsi)` for an
    auxiliary craft (`98MIDxxxx`). `vendor_id` and `manufacturer_id` are two
    readings of one 42-bit field: a `FieldState[str]` of up to seven
    characters, and the `ManufacturerId` of three properties. Every other
    property the wire can leave without a value is a
    `marlin.field.FieldState`. The constructor accepts
    `FieldState[T] | T | None` for the keyword of each field-state property
    and defaults every such keyword to `FieldState.NotAvailable()`;
    `manufacturer_id` defaults to a `ManufacturerId` with every property not
    available, and `extent` to dimensions with every property not available.
    `vdes_capabilities` is plain and defaults to
    `VdesCapabilities.AIS_ONLY`, the wire code 0.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        ship_type: FieldState[ShipType] | ShipType | None = None,
        vendor_id: FieldState[str] | str | None = None,
        manufacturer_id: ManufacturerId | None = None,
        call_sign: FieldState[str] | str | None = None,
        extent: Type24BExtent | None = None,
        epfd: FieldState[EpfdType] | EpfdType | None = None,
        vdes_capabilities: VdesCapabilities = ...,
    ) -> StaticDataB24B: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def ship_type(self) -> FieldState[ShipType]: ...
    @property
    def vendor_id(self) -> FieldState[str]: ...
    @property
    def manufacturer_id(self) -> ManufacturerId: ...
    @property
    def call_sign(self) -> FieldState[str]: ...
    @property
    def extent(self) -> Type24BExtent: ...
    @property
    def epfd(self) -> FieldState[EpfdType]: ...
    @property
    def vdes_capabilities(self) -> VdesCapabilities: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class BaseStationReport:
    """Base station report (Type 4) or UTC/date response (Type 11).

    Both types share this class, and `AisMessage.type_tag` tells them apart.
    The date, time, position and EPFD properties are
    `marlin.field.FieldState`s; `long_range_broadcast_requested` is the
    transmission control for the Type 27 satellite message. The constructor
    accepts `FieldState[T] | T | None` for the keyword of each field-state
    property and defaults every such keyword to `FieldState.NotAvailable()`.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        year: FieldState[int] | int | None = None,
        month: FieldState[int] | int | None = None,
        day: FieldState[int] | int | None = None,
        hour: FieldState[int] | int | None = None,
        minute: FieldState[int] | int | None = None,
        second: FieldState[int] | int | None = None,
        position_accuracy: bool = False,
        longitude_deg: FieldState[float] | float | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        epfd: FieldState[EpfdType] | EpfdType | None = None,
        long_range_broadcast_requested: bool = False,
        raim: bool = False,
        radio_status: int = 0,
    ) -> BaseStationReport: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def year(self) -> FieldState[int]: ...
    @property
    def month(self) -> FieldState[int]: ...
    @property
    def day(self) -> FieldState[int]: ...
    @property
    def hour(self) -> FieldState[int]: ...
    @property
    def minute(self) -> FieldState[int]: ...
    @property
    def second(self) -> FieldState[int]: ...
    @property
    def position_accuracy(self) -> bool: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def epfd(self) -> FieldState[EpfdType]: ...
    @property
    def long_range_broadcast_requested(self) -> bool: ...
    @property
    def raim(self) -> bool: ...
    @property
    def radio_status(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class LongRangePositionReport:
    """Satellite (long-range) position report (Type 27).

    The navigation status, position, speed and course properties are
    `marlin.field.FieldState`s; speed is in whole knots and course in whole
    degrees. `high_position_latency` is True when the position latency is
    above 5 seconds (wire bit 1). The constructor accepts
    `FieldState[T] | T | None` for the keyword of each field-state property
    and defaults every such keyword to `FieldState.NotAvailable()`;
    `high_position_latency` defaults to True, the wire code 1.
    """

    def __new__(
        cls,
        *,
        mmsi: int = 0,
        position_accuracy: bool = False,
        raim: bool = False,
        navigation_status: FieldState[NavStatus] | NavStatus | None = None,
        longitude_deg: FieldState[float] | float | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        speed_over_ground_kn: FieldState[int] | int | None = None,
        course_over_ground_deg: FieldState[int] | int | None = None,
        high_position_latency: bool = True,
    ) -> LongRangePositionReport: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def position_accuracy(self) -> bool: ...
    @property
    def raim(self) -> bool: ...
    @property
    def navigation_status(self) -> FieldState[NavStatus]: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def speed_over_ground_kn(self) -> FieldState[int]: ...
    @property
    def course_over_ground_deg(self) -> FieldState[int]: ...
    @property
    def high_position_latency(self) -> bool: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Other:
    def __new__(
        cls,
        *,
        msg_type: int = 0,
        raw_payload: bytes | None = None,
        total_bits: int = 0,
    ) -> Other: ...
    @property
    def msg_type(self) -> int: ...
    @property
    def raw_payload(self) -> bytes: ...
    @property
    def total_bits(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# A later version can add a class.
AisMessageBody: TypeAlias = Union[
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

ClockMode: TypeAlias = Literal["auto", "manual"]

@disjoint_base
class ShortPayload:
    """What the decoder does with a payload shorter than its type's floor
    (binding class for `ShortPayload`).

    One of two variant classes: `ShortPayload.Reject()`, the default, fails
    the message with `AisError`; `ShortPayload.Pad(max_bits)` appends zero
    bits up to the floor when at most `max_bits` bits are missing, and
    reports `AisCorrection.PaddedShort` on the message. A payload too short
    to hold the message type, repeat indicator and MMSI is never padded.
    """

    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...

    @final
    class Reject(ShortPayload):
        """Fail the message with `AisError`. The default."""

        __match_args__ = ()
        def __new__(cls) -> Self: ...

    @final
    class Pad(ShortPayload):
        """Append zero bits up to the floor when at most `max_bits` bits are
        missing, and report `AisCorrection.PaddedShort`. A payload too short
        to hold the message type, repeat indicator and MMSI fails."""

        __match_args__ = ("max_bits",)
        def __new__(cls, max_bits: int) -> Self: ...
        @property
        def max_bits(self) -> int: ...

@final
class LongPayload:
    """What the decoder does with a payload longer than its type's ceiling
    (binding class for `LongPayload`). `ACCEPT`, the default, decodes the
    message, ignores the trailing bits and reports
    `AisCorrection.IgnoredTrailing`; `REJECT` fails the message with
    `AisError`.
    """

    ACCEPT: LongPayload
    REJECT: LongPayload
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AisDecodeOptions:
    """Frozen payload length policy of an `AisParser` (binding class for
    `AisDecodeOptions`). `AisDecodeOptions()` is the default,
    `ShortPayload.Reject()` and `LongPayload.ACCEPT`: a payload below its
    type's floor fails, and one above its ceiling decodes with the trailing
    bits ignored. Pass the policies as keywords, or chain
    `.with_short_payload(...)` / `.with_long_payload(...)`.
    """

    def __new__(
        cls,
        *,
        short_payload: ShortPayload | None = None,
        long_payload: LongPayload | None = None,
    ) -> AisDecodeOptions: ...
    @property
    def short_payload(self) -> ShortPayload: ...
    @property
    def long_payload(self) -> LongPayload: ...
    def with_short_payload(self, policy: ShortPayload) -> AisDecodeOptions: ...
    def with_long_payload(self, policy: LongPayload) -> AisDecodeOptions: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@disjoint_base
class AisCorrection:
    """A change the decoder made to a payload's length so that its layout
    fits (binding class for `AisCorrection`), carried in
    `AisMessage.corrections`.

    One of two variant classes: `AisCorrection.PaddedShort(floor_bits,
    total_bits)`, a short payload padded with zero bits up to the floor
    under `ShortPayload.Pad`; or `AisCorrection.IgnoredTrailing(
    ceiling_bits, total_bits)`, a long payload whose bits past the ceiling
    were ignored under `LongPayload.ACCEPT`. `total_bits` is the payload
    length as received.
    """

    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...

    @final
    class PaddedShort(AisCorrection):
        """A short payload padded with zero bits up to `floor_bits`."""

        __match_args__ = ("floor_bits", "total_bits")
        def __new__(cls, floor_bits: int, total_bits: int) -> Self: ...
        @property
        def floor_bits(self) -> int: ...
        @property
        def total_bits(self) -> int: ...

    @final
    class IgnoredTrailing(AisCorrection):
        """A long payload whose bits past `ceiling_bits` were ignored."""

        __match_args__ = ("ceiling_bits", "total_bits")
        def __new__(cls, ceiling_bits: int, total_bits: int) -> Self: ...
        @property
        def ceiling_bits(self) -> int: ...
        @property
        def total_bits(self) -> int: ...

# A later version can add a string, for a message whose type tag is
# "other" today.
TypeTag: TypeAlias = Literal[
    "type1",
    "type2",
    "type3",
    "type4",
    "type5",
    "type9",
    "type11",
    "type18",
    "type19",
    "type21",
    "type24a",
    "type24b",
    "type27",
    "other",
]

@final
class AisMessage:
    def __new__(
        cls,
        *,
        is_own_ship: bool,
        type_tag: TypeTag,
        body: AisMessageBody,
        repeat_indicator: int = 0,
        corrections: Sequence[AisCorrection] | None = None,
    ) -> AisMessage: ...
    @property
    def is_own_ship(self) -> bool: ...
    @property
    def repeat_indicator(self) -> int: ...
    @property
    def type_tag(self) -> TypeTag: ...
    @property
    def body(self) -> AisMessageBody: ...
    @property
    def corrections(self) -> tuple[AisCorrection, ...]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TaggedAisMessage:
    """A tagged message: a decoded AIS message together with the TAG blocks
    of the lines that carried it. `AisParser.next_tagged_message()` and
    `AisParser.tagged()` yield it.

    `message` is the `AisMessage`, as `AisParser.next_message()` yields
    it. `tag_blocks` is a `marlin.envelope.TagBlocks`: the TAG block run
    of the line of each fragment, or, for a fragment whose line is in a
    TAG block group, the runs of every line of the group, read as one
    TAG block run in the order sent. A group stands once for a message.
    It is empty when none of the lines had a TAG block.

    So `tag_blocks.source` and `tag_blocks.unix_time` are the `s:` and
    the `c:` of the message: the last of each among its TAG blocks."""

    @property
    def message(self) -> AisMessage:
        """The decoded message."""
    @property
    def tag_blocks(self) -> TagBlocks:
        """The TAG blocks of the lines that carried the message, as one TAG
        block run."""
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class DiscardedPartial:
    """A discard record: the report of one partial, a multi-fragment AIS
    message whose fragments had not all arrived, that the reassembler of
    an `AisParser` gave up.

    `cause` says why: `"replaced"` (a new first fragment arrived on its
    channel and sequential id), `"timed_out"` (it waited longer than the
    age limit for its next fragment), `"evicted"` (it was the oldest when
    a new partial opened with every slot full) or `"out_of_order"` (a
    fragment arrived on its channel and sequential id with a fragment
    number or a fragment count it did not expect; a first fragment is
    never out of order, see `"replaced"`). A later version can add a
    string. `fragments` is how many fragments it held, never 0; a
    fragment that was out of order is not among them, it raised its own
    `ReassemblyError`. `channel` is its channel as one byte, as a rule
    `b"A"` or `b"B"`, or `None` when its sentences gave none.
    `sequential_id` is its sequential id.

    Two records are equal when they have the same cause, the same count
    of fragments, the same channel and the same sequential id."""

    @property
    def cause(self) -> DiscardCause:
        """Why the partial was discarded: `"replaced"`, `"timed_out"`,
        `"evicted"` or `"out_of_order"`. A later version can add a string."""
    @property
    def fragments(self) -> int:
        """How many fragments the partial held. Never 0: a partial holds at
        least its first fragment."""
    @property
    def channel(self) -> bytes | None:
        """The channel of the partial as one byte, or `None` when its
        sentences gave none."""
    @property
    def sequential_id(self) -> int:
        """The sequential id of the partial."""
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AisParser:
    """AIS parser with multi-fragment reassembly and a clock mode.

    Two pulls, and a parser is driven by one of them. `next_message()`,
    and a `for` loop over the parser, yield an `AisMessage` for each
    message and ignore the TAG blocks of the feed. `next_tagged_message()`
    and `tagged()` yield a `TaggedAisMessage`: the message with the TAG
    blocks of the lines that carried it, those of its whole TAG block
    group when a `g:` field links its line into one.

    Two age limits, each off when `None`: `timeout_ms` for a partial that
    waits for its next fragment, and `group_timeout_ms` for an open TAG
    block group that waits for its next line. `max_open_groups` and
    `max_group_lines` are the limits of the groups, as for
    `marlin.envelope.TagBlockGroupAssembler`. The three group arguments
    are keyword-only and matter to the tagged pull alone.

    `checksum`, keyword-only, is the checksum policy of the parser:
    `marlin.envelope.ChecksumPolicy.REQUIRED` unless given. It holds for
    both pulls.

    `max_line_len`, keyword-only and taken by `streaming()` alone, is the
    maximum line length in bytes, as for
    `marlin.envelope.StreamingParser`.

    The clock:
    - no age limit set: nothing times out, and the parser never reads
      the clock.
    - an age limit set, `clock="auto"` (default): reads
      `time.monotonic_ns` and ticks at the start of every pull that uses
      an age limit.
    - an age limit set, `clock="manual"`: the caller ticks through
      `tick(now_ms=...)`; the clock starts at 0. Never touches Python's
      `time` module. Enables deterministic replay of historical data.

    `clock`, keyword-only, is `"auto"` or `"manual"`; any other string
    raises `ValueError`.

    One clock serves both age limits.

    `options`, keyword-only, is the payload length policy of both pulls, an
    `AisDecodeOptions`; `None` is the default policy.
    """

    @staticmethod
    def one_shot(
        timeout_ms: int | None = None,
        *,
        clock: ClockMode = "auto",
        max_open_groups: int = 16,
        max_group_lines: int = 16,
        group_timeout_ms: int | None = None,
        checksum: ChecksumPolicy = ...,
        options: AisDecodeOptions | None = None,
    ) -> AisParser: ...
    @staticmethod
    def streaming(
        timeout_ms: int | None = None,
        *,
        clock: ClockMode = "auto",
        max_line_len: int = 4096,
        max_open_groups: int = 16,
        max_group_lines: int = 16,
        group_timeout_ms: int | None = None,
        checksum: ChecksumPolicy = ...,
        options: AisDecodeOptions | None = None,
    ) -> AisParser: ...
    @property
    def options(self) -> AisDecodeOptions: ...
    def feed(self, data: bytes) -> None: ...
    def tick(self, now_ms: int) -> None:
        """Manual-clock tick — advance the clock to `now_ms`.

        Partials last touched more than `timeout_ms` ago are discarded here;
        each timeout surfaces as a `PartialDiscardedError` from a later
        `next_message()` or `next_tagged_message()` call. Open TAG block
        groups last touched more than `group_timeout_ms` ago are discarded
        here too; each surfaces as a `GroupDiscardedError` from a later
        `next_tagged_message()` call.

        Only valid when the parser was built with `clock="manual"`.
        Raises `ValueError` otherwise."""
    def next_message(self) -> AisMessage | None:
        """Return the next decoded AIS message, or `None` when there is
        nothing to yield until more bytes are fed or a partial times out.
        Raises `AisError` or `ReassemblyError` on decode or reassembly
        failure. An envelope failure is an `AisError` whose cause is the
        `EnvelopeError`; a one-shot parser raises it for a frame with a
        truncated sentence.

        A `ReassemblyError` is raised for a fragment out of order, and a
        `PartialDiscardedError`, its subclass, once for each partial the
        reassembler discards; its `partial` is the discard record, with
        the cause and how many fragments the partial held."""
    def next_tagged_message(self) -> TaggedAisMessage | None:
        """Return the next decoded AIS message as a `TaggedAisMessage`, with
        the TAG blocks of the lines that carried it, or `None` when there
        is nothing to yield until more bytes are fed or an age limit
        passes. Drive a parser with this pull or with `next_message()`,
        not both.

        The lines that a `g:` field links into a TAG block group are held
        until the last line of the group arrives. Each message of the
        group then comes with the TAG blocks of every line of it, so a
        feed that sends `s:` and `c:` on one line of a group gives them to
        the message. The order of what the pull yields is that of the
        Rust pull:
        <https://docs.rs/marlin-ais/latest/marlin_ais/struct.AisFragmentParser.html#method.next_tagged_message>

        Raises what `next_message()` raises and, for a line that is then
        not decoded: `marlin.envelope.EnvelopeGroupError` for a line that
        cannot join the group its `g:` field claims, and
        `GroupDiscardedError`, once for each open group that is discarded,
        with the lines the group held. `next_message()` ignores `g:` and
        decodes every sentence."""
    def tagged(self, strict: bool = False) -> Iterator[TaggedAisMessage]:
        """Iterate over the tagged messages, as `iter()` does over the
        messages. Lenient iteration, the default, skips a `MarlinError` and
        raises any other exception. Strict iteration (`strict=True`) raises
        the `MarlinError` too."""
    def __iter__(self) -> Iterator[AisMessage]: ...
    def iter(self, strict: bool = False) -> Iterator[AisMessage]:
        """Iterate over the messages. Lenient iteration, the default and what
        `for msg in parser` does, skips a `MarlinError` and raises any
        other exception. Strict iteration (`strict=True`) raises the
        `MarlinError` too."""
    def __enter__(self) -> AisParser: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_val: BaseException | None,
        exc_tb: TracebackType | None,
    ) -> Literal[False]: ...

@final
class BitReader:
    def __new__(cls, data: bytes, total_bits: int) -> BitReader: ...
    def u(self, n: int) -> int: ...
    def i(self, n: int) -> int: ...
    def b(self) -> bool: ...
    def string(self, chars: int) -> str: ...
    def skip(self, n: int) -> None:
        """Move the cursor `n` bits on and read none of them. `n` has no
        limit of 64, as the width of `u` and `i` has. A skip past the
        end of the payload raises nothing: a `u`, `i` or `b` read after
        it returns zeros and `string` returns an empty string, and
        `remaining()` is 0 once the cursor is at or past `total_bits`."""
    def remaining(self) -> int: ...
    def position(self) -> int:
        """The position of the cursor, in bits from the start of the
        payload. A read or a skip past the end moves the cursor as one
        before the end does, so the position can be above `total_bits`.
        It stops at `2 * sys.maxsize + 1`, the largest count a machine
        word holds."""

__all__ = [
    "AidToNavigationReport",
    "AisCorrection",
    "AisDecodeOptions",
    "AisError",
    "AisMessage",
    "AisMessageBody",
    "AisParser",
    "AisVersion",
    "AltitudeSensor",
    "AtonType",
    "BaseStationReport",
    "BitReader",
    "ClockMode",
    "Dimensions",
    "DiscardedPartial",
    "EpfdType",
    "Eta",
    "ExtendedPositionReportB",
    "GroupDiscardedError",
    "HazardCategory",
    "LongPayload",
    "LongRangePositionReport",
    "ManoeuvreIndicator",
    "ManufacturerId",
    "NavStatus",
    "Other",
    "PartialDiscardedError",
    "PositionReportA",
    "PositionReportB",
    "PositioningStatus",
    "RateOfTurn",
    "ReassemblyError",
    "SarAircraftPositionReport",
    "ShipCategory",
    "ShipSubtype",
    "ShipType",
    "ShortPayload",
    "StaticAndVoyageA",
    "StaticDataB24A",
    "StaticDataB24B",
    "TaggedAisMessage",
    "Timestamp",
    "TransmitPower",
    "TurnDirection",
    "Type24BExtent",
    "TypeTag",
    "VdesCapabilities",
]
