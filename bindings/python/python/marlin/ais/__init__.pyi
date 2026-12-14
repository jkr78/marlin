"""Type stubs for marlin.ais — typed AIS decoders + reassembly.

Every message attribute the wire can leave without a value is a
`marlin.field.FieldState`. The getter returns `FieldState[T]` only; the
constructor accepts `FieldState[T] | T | None` and coerces a bare value to
`FieldState.Value` and `None` to `FieldState.NotAvailable()`, which is also
the keyword default. `RateOfTurn`, `Timestamp` and `Type24BExtent` are sum
types with one nested variant class each per Rust variant (ADR-0009), as are
`ShortPayload` and `AisCorrection`, the payload length policy and the
report of what it did (ADR-0020).
"""

from __future__ import annotations

from collections.abc import Sequence
from types import TracebackType
from typing import Literal, Union, final

from typing_extensions import Self, TypeAlias, disjoint_base

from .. import MarlinError
from ..field import FieldState

class AisError(MarlinError):
    """An AIS decode failed for a structural reason: the envelope, the
    AIVDM wrapper, the armor, a payload length outside its type's layout,
    or reassembly. A field's value never fails the message.

    `variant` names the reason: `"envelope"` (the `EnvelopeError` is the
    `__cause__`), `"not_an_ais_sentence"`, `"malformed_wrapper"`,
    `"invalid_armor_char"`, `"invalid_fill_bits"`, `"payload_too_short"`,
    `"payload_too_long"`, `"payload_below_floor"`,
    `"payload_above_ceiling"`, `"reassembly_out_of_order"`,
    `"reassembly_timeout"` or `"other"`.

    A payload outside its type's layout carries the numbers:
    `"payload_below_floor"` sets `msg_type`, `total_bits` and `floor_bits`,
    and `"payload_above_ceiling"` sets `msg_type`, `total_bits` and
    `ceiling_bits`. The other bound is `None` on each, and all four are
    `None` on every other variant. `"payload_too_short"` is a payload with
    no message type to name: fewer than 6 bits, or a fill-bits count
    larger than the payload.
    """

    variant: str
    msg_type: int | None
    total_bits: int | None
    floor_bits: int | None
    ceiling_bits: int | None

class ReassemblyError(AisError):
    """Multi-sentence reassembly failed: a fragment out of order
    (`variant` `"reassembly_out_of_order"`) or a partial message that timed
    out (`variant` `"reassembly_timeout"`)."""

@final
class NavStatus:
    """Navigation status, int values the 4-bit wire codes 0 to 8 and 14.

    Code 15 (not defined) is `FieldState.NotAvailable()` and the reserved
    codes 9 to 13 are `FieldState.Invalid(code)` on the message.
    """

    UNDERWAY_USING_ENGINE: NavStatus
    AT_ANCHOR: NavStatus
    NOT_UNDER_COMMAND: NavStatus
    RESTRICTED_MANEUVERABILITY: NavStatus
    CONSTRAINED_BY_DRAFT: NavStatus
    MOORED: NavStatus
    AGROUND: NavStatus
    ENGAGED_IN_FISHING: NavStatus
    UNDERWAY_SAILING: NavStatus
    AIS_SART_ACTIVE: NavStatus
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class ManeuverIndicator:
    """Special manoeuvre indicator, int values the 2-bit wire codes 1 and 2.

    Code 0 is `FieldState.NotAvailable()` and the reserved code 3 is
    `FieldState.Invalid(3)` on the message.
    """

    NO_SPECIAL: ManeuverIndicator
    SPECIAL: ManeuverIndicator
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TurnDirection:
    """Direction of a ±127 "no turn indicator" rate-of-turn status, carried
    by `RateOfTurn.NoIndicator(direction)`.

    The int values are enum discriminants (RIGHT = 0, LEFT = 1), not wire
    codes; on the wire the statuses are raw ROT +127 and −127.
    """

    RIGHT: TurnDirection
    LEFT: TurnDirection
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PositioningStatus:
    """Status of the positioning system when a timestamp field carries a
    status instead of a second, carried by
    `Timestamp.PositioningStatus(status)`. Int values are the 6-bit
    timestamp wire codes 61, 62 and 63.
    """

    MANUAL_INPUT: PositioningStatus
    DEAD_RECKONING: PositioningStatus
    INOPERATIVE: PositioningStatus
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AltitudeSensor:
    """Source of a SAR aircraft's altitude (Type 9). Int values are the
    wire codes: GNSS = 0, BAROMETRIC = 1."""

    GNSS: AltitudeSensor
    BAROMETRIC: AltitudeSensor
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AtonType:
    """Type of aid to navigation (Type 21, ITU-R M.1371-5 Table 74).
    Int values are the 5-bit wire codes 0 to 31; codes 5 to 19 are fixed
    AtoN, 20 to 31 floating AtoN, 0 to 4 neither."""

    NOT_SPECIFIED: AtonType
    REFERENCE_POINT: AtonType
    RACON: AtonType
    FIXED_STRUCTURE_OFFSHORE: AtonType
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
    """Electronic position-fixing device type, int values the 4-bit wire
    codes 1 to 8 and 15.

    Code 0 (undefined) is `FieldState.NotAvailable()` and the reserved
    codes 9 to 14 are `FieldState.Invalid(code)` on the message.
    """

    GPS: EpfdType
    GLONASS: EpfdType
    COMBINED_GPS_GLONASS: EpfdType
    LORAN_C: EpfdType
    CHAYKA: EpfdType
    INTEGRATED_NAVIGATION: EpfdType
    SURVEYED: EpfdType
    GALILEO: EpfdType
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
    """Ship category of a ship type: what the ship is, or what it is
    engaged in (ITU-R M.1371-6 Table 51). The int value is the lowest
    Table 51 code of the ship category: `TANKER` is 80 for the codes
    80 to 89, `SPECIAL_PURPOSE` is 1 for the codes 1 to 9 and
    `LOCAL_VESSEL` is 56 for the codes 56 and 57.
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
    """IMO hazard or pollutant category of what a ship carries, int values
    the second digit 1 to 4 of the ITU-R M.1371-6 Table 51 code.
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
    `FieldState.Invalid(code)`. `hazard` and `subtype` are each `None`
    when the code states none; no code states both. A code the table
    reserves keeps the ship category of its group: `ShipType(87)` is a
    tanker with `hazard` and `subtype` `None`. `int(ship_type)` is the
    code.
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

    Each attribute is a `FieldState[int]`: the wire code 0 is
    `FieldState.NotAvailable()`, the field maximum (511 to bow or stern,
    63 to port or starboard) is `FieldState.AtLeast(511)` /
    `FieldState.AtLeast(63)`.
    """

    def __new__(
        cls,
        to_bow_m: FieldState[int] | int | None = ...,
        to_stern_m: FieldState[int] | int | None = ...,
        to_port_m: FieldState[int] | int | None = ...,
        to_starboard_m: FieldState[int] | int | None = ...,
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
    """Estimated time of arrival of a Type 5 report.

    Each attribute is a `FieldState[int]` with its own not-available code
    (month 0, day 0, hour 24, minute 60); a code the standard leaves
    undefined (month 13 to 15, hour 25 to 31, minute 61 to 63) is
    `FieldState.Invalid(code)`.
    """

    def __new__(
        cls,
        month: FieldState[int] | int | None = ...,
        day: FieldState[int] | int | None = ...,
        hour: FieldState[int] | int | None = ...,
        minute: FieldState[int] | int | None = ...,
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

# The three sum types below are not `@final`: their variant classes derive
# from them. `@disjoint_base` is what stubtest requires of a PyO3 base.
@disjoint_base
class RateOfTurn:
    """Rate of turn of a Class A position report, carried as
    `PositionReportA.rate_of_turn: FieldState[RateOfTurn]`.

    Not instantiable; construct one of the two variant classes and read
    one with `isinstance` or `match`.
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

    Not instantiable; construct one of the two variant classes and read
    one with `isinstance` or `match`. The wire code 60 is
    `FieldState.NotAvailable()` on the message.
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

    Not instantiable; construct one of the two variant classes and read
    one with `isinstance` or `match`. The variant is decided by the MMSI
    prefix (ADR-0002): an auxiliary craft (`98MIDxxxx`) sends its mother
    ship's MMSI where every other station sends dimensions.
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
    """Class A position report (Types 1, 2 and 3).

    Field-state attributes: `navigation_status`, `rate_of_turn`,
    `speed_over_ground_kn` (`FieldState.AtLeast(102.2)` on the over-range
    code), `longitude_deg`, `latitude_deg`, `course_over_ground_deg`,
    `true_heading_deg`, `timestamp`, `special_maneuver`. The flags, `mmsi`
    and `radio_status` are plain.
    """

    def __new__(
        cls,
        mmsi: int = ...,
        navigation_status: FieldState[NavStatus] | NavStatus | None = ...,
        rate_of_turn: FieldState[RateOfTurn] | RateOfTurn | None = ...,
        speed_over_ground_kn: FieldState[float] | float | None = ...,
        position_accuracy: bool = ...,
        longitude_deg: FieldState[float] | float | None = ...,
        latitude_deg: FieldState[float] | float | None = ...,
        course_over_ground_deg: FieldState[float] | float | None = ...,
        true_heading_deg: FieldState[int] | int | None = ...,
        timestamp: FieldState[Timestamp] | Timestamp | None = ...,
        special_maneuver: FieldState[ManeuverIndicator] | ManeuverIndicator | None = ...,
        raim: bool = ...,
        radio_status: int = ...,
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
    def special_maneuver(self) -> FieldState[ManeuverIndicator]: ...
    @property
    def raim(self) -> bool: ...
    @property
    def radio_status(self) -> int: ...

@final
class StaticAndVoyageA:
    """Class A static and voyage data (Type 5).

    Field-state attributes: `imo_number`, `call_sign`, `vessel_name`,
    `ship_type`, `epfd`, `draught_m` (`FieldState.AtLeast(25.5)` on the
    over-range code), `destination` and `dte`, which is
    `FieldState.NotAvailable()` on a 420- or 422-bit payload that ends
    before the DTE bit. `dimensions` and `eta` carry a field state per
    member.
    """

    def __new__(
        cls,
        mmsi: int = ...,
        ais_version: AisVersion = ...,
        imo_number: FieldState[int] | int | None = ...,
        call_sign: FieldState[str] | str | None = ...,
        vessel_name: FieldState[str] | str | None = ...,
        ship_type: FieldState[ShipType] | ShipType | None = ...,
        dimensions: Dimensions | None = ...,
        epfd: FieldState[EpfdType] | EpfdType | None = ...,
        eta: Eta | None = ...,
        draught_m: FieldState[float] | float | None = ...,
        destination: FieldState[str] | str | None = ...,
        dte: FieldState[bool] | bool | None = ...,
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

@final
class SarAircraftPositionReport:
    """Type 9 standard SAR aircraft position report.

    `altitude_m` and `speed_over_ground_kn` are `FieldState[int]` in whole
    metres / whole knots: 4095 / 1023 are `FieldState.NotAvailable()`, the
    over-range codes 4094 / 1022 are `FieldState.AtLeast(4094)` /
    `FieldState.AtLeast(1022)`. No heading, rate of turn or navigational
    status exists; `dte` is a plain `bool`.
    """

    def __new__(
        cls,
        mmsi: int = ...,
        altitude_m: FieldState[int] | int | None = ...,
        speed_over_ground_kn: FieldState[int] | int | None = ...,
        position_accuracy: bool = ...,
        longitude_deg: FieldState[float] | float | None = ...,
        latitude_deg: FieldState[float] | float | None = ...,
        course_over_ground_deg: FieldState[float] | float | None = ...,
        timestamp: FieldState[Timestamp] | Timestamp | None = ...,
        altitude_sensor: AltitudeSensor = ...,
        dte: bool = ...,
        assigned_flag: bool = ...,
        raim: bool = ...,
        radio_status: int = ...,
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

@final
class PositionReportB:
    """Class B CS position report (Type 18). The position, speed, course,
    heading and timestamp attributes are field states as on
    `PositionReportA`; the Class B capability flags are plain."""

    def __new__(
        cls,
        mmsi: int = ...,
        speed_over_ground_kn: FieldState[float] | float | None = ...,
        position_accuracy: bool = ...,
        longitude_deg: FieldState[float] | float | None = ...,
        latitude_deg: FieldState[float] | float | None = ...,
        course_over_ground_deg: FieldState[float] | float | None = ...,
        true_heading_deg: FieldState[int] | int | None = ...,
        timestamp: FieldState[Timestamp] | Timestamp | None = ...,
        class_b_cs_flag: bool = ...,
        class_b_display_flag: bool = ...,
        class_b_dsc_flag: bool = ...,
        class_b_band_flag: bool = ...,
        class_b_message22_flag: bool = ...,
        assigned_flag: bool = ...,
        raim: bool = ...,
        radio_status: int = ...,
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

@final
class ExtendedPositionReportB:
    """Class B extended position report (Type 19): the Type 18 position
    attributes plus the Type 5 static tail (`vessel_name`, `ship_type`,
    `dimensions`, `epfd`). `dte` is a plain `bool`."""

    def __new__(
        cls,
        mmsi: int = ...,
        speed_over_ground_kn: FieldState[float] | float | None = ...,
        position_accuracy: bool = ...,
        longitude_deg: FieldState[float] | float | None = ...,
        latitude_deg: FieldState[float] | float | None = ...,
        course_over_ground_deg: FieldState[float] | float | None = ...,
        true_heading_deg: FieldState[int] | int | None = ...,
        timestamp: FieldState[Timestamp] | Timestamp | None = ...,
        vessel_name: FieldState[str] | str | None = ...,
        ship_type: FieldState[ShipType] | ShipType | None = ...,
        dimensions: Dimensions | None = ...,
        epfd: FieldState[EpfdType] | EpfdType | None = ...,
        raim: bool = ...,
        dte: bool = ...,
        assigned_flag: bool = ...,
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

@final
class AidToNavigationReport:
    """Type 21 aid-to-navigation report.

    `name` joins the 20-character name with the optional extension (up to
    14 more characters) and trims trailing `@` / spaces; an `@` inside the
    name is kept; all padding is `FieldState.NotAvailable()`. `dimensions`
    carries a field state per member and is all not available for virtual
    AtoN and reference points. `aton_status` is the plain 8-bit field.
    """

    def __new__(
        cls,
        mmsi: int = ...,
        aton_type: AtonType = ...,
        name: FieldState[str] | str | None = ...,
        position_accuracy: bool = ...,
        longitude_deg: FieldState[float] | float | None = ...,
        latitude_deg: FieldState[float] | float | None = ...,
        dimensions: Dimensions | None = ...,
        epfd: FieldState[EpfdType] | EpfdType | None = ...,
        timestamp: FieldState[Timestamp] | Timestamp | None = ...,
        off_position: bool = ...,
        aton_status: int = ...,
        raim: bool = ...,
        virtual_aton: bool = ...,
        assigned_flag: bool = ...,
    ) -> AidToNavigationReport: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def aton_type(self) -> AtonType: ...
    @property
    def name(self) -> FieldState[str]: ...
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

@final
class StaticDataB24A:
    def __new__(
        cls,
        mmsi: int = ...,
        vessel_name: FieldState[str] | str | None = ...,
    ) -> StaticDataB24A: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def vessel_name(self) -> FieldState[str]: ...

@final
class StaticDataB24B:
    """Class B static data Part B (Type 24 Part B). `extent` is a
    `Type24BExtent`: dimensions for every ordinary MMSI, the mother ship's
    MMSI for an auxiliary craft; it defaults to dimensions with every
    member not available."""

    def __new__(
        cls,
        mmsi: int = ...,
        ship_type: FieldState[ShipType] | ShipType | None = ...,
        vendor_id: FieldState[str] | str | None = ...,
        call_sign: FieldState[str] | str | None = ...,
        extent: Type24BExtent | None = ...,
        epfd: FieldState[EpfdType] | EpfdType | None = ...,
    ) -> StaticDataB24B: ...
    @property
    def mmsi(self) -> int: ...
    @property
    def ship_type(self) -> FieldState[ShipType]: ...
    @property
    def vendor_id(self) -> FieldState[str]: ...
    @property
    def call_sign(self) -> FieldState[str]: ...
    @property
    def extent(self) -> Type24BExtent: ...
    @property
    def epfd(self) -> FieldState[EpfdType]: ...

@final
class BaseStationReport:
    """Base station report (Type 4) or UTC/date response (Type 11); both
    share this class and `AisMessage.type_tag` tells them apart. The date,
    time, position and EPFD attributes are field states."""

    def __new__(
        cls,
        mmsi: int = ...,
        year: FieldState[int] | int | None = ...,
        month: FieldState[int] | int | None = ...,
        day: FieldState[int] | int | None = ...,
        hour: FieldState[int] | int | None = ...,
        minute: FieldState[int] | int | None = ...,
        second: FieldState[int] | int | None = ...,
        position_accuracy: bool = ...,
        longitude_deg: FieldState[float] | float | None = ...,
        latitude_deg: FieldState[float] | float | None = ...,
        epfd: FieldState[EpfdType] | EpfdType | None = ...,
        raim: bool = ...,
        radio_status: int = ...,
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
    def raim(self) -> bool: ...
    @property
    def radio_status(self) -> int: ...

@final
class LongRangePositionReport:
    """Long-range (satellite) position report (Type 27). Speed is in whole
    knots and course in whole degrees. `gnss_position_current` is True when
    the position is the current GNSS position (wire bit 0)."""

    def __new__(
        cls,
        mmsi: int = ...,
        position_accuracy: bool = ...,
        raim: bool = ...,
        navigation_status: FieldState[NavStatus] | NavStatus | None = ...,
        longitude_deg: FieldState[float] | float | None = ...,
        latitude_deg: FieldState[float] | float | None = ...,
        speed_over_ground_kn: FieldState[int] | int | None = ...,
        course_over_ground: FieldState[int] | int | None = ...,
        gnss_position_current: bool = ...,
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
    def course_over_ground(self) -> FieldState[int]: ...
    @property
    def gnss_position_current(self) -> bool: ...

@final
class Other:
    def __new__(
        cls,
        msg_type: int = ...,
        raw_payload: bytes | None = ...,
        total_bits: int = ...,
    ) -> Other: ...
    @property
    def msg_type(self) -> int: ...
    @property
    def raw_payload(self) -> bytes: ...
    @property
    def total_bits(self) -> int: ...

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
    """What the decoder does with a payload shorter than its type's floor.

    Not instantiable; construct one of the two variant classes.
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
    """What the decoder does with a payload longer than its type's ceiling.

    `ACCEPT` (the default) decodes, ignores the trailing bits and reports
    `AisCorrection.IgnoredTrailing`; `REJECT` fails with `AisError`.
    """

    ACCEPT: LongPayload
    REJECT: LongPayload
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AisDecodeOptions:
    """The payload length policy of an `AisParser`. The default fails a
    payload below its type's floor and accepts one above its ceiling."""

    def __new__(
        cls,
        *,
        short_payload: ShortPayload | None = ...,
        long_payload: LongPayload | None = ...,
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
    fits, carried in `AisMessage.corrections`. `total_bits` is the payload
    length as received.

    Not instantiable; construct one of the two variant classes.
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

@final
class AisMessage:
    def __new__(
        cls,
        is_own_ship: bool,
        type_tag: str,
        body: AisMessageBody,
        repeat_indicator: int = 0,
        corrections: Sequence[AisCorrection] = ...,
    ) -> AisMessage: ...
    @property
    def is_own_ship(self) -> bool: ...
    @property
    def repeat_indicator(self) -> int: ...
    @property
    def type_tag(self) -> str: ...
    @property
    def body(self) -> AisMessageBody: ...
    @property
    def corrections(self) -> tuple[AisCorrection, ...]: ...

@final
class _AisIterator:
    def __iter__(self) -> _AisIterator: ...
    def __next__(self) -> AisMessage: ...

@final
class AisParser:
    @staticmethod
    def one_shot(
        timeout_ms: int | None = ...,
        clock: ClockMode | None = ...,
        options: AisDecodeOptions | None = ...,
    ) -> AisParser: ...
    @staticmethod
    def streaming(
        timeout_ms: int | None = ...,
        clock: ClockMode | None = ...,
        max_size: int = ...,
        options: AisDecodeOptions | None = ...,
    ) -> AisParser: ...
    @property
    def options(self) -> AisDecodeOptions: ...
    def feed(self, data: bytes) -> None: ...
    def tick(self, now_ms: int) -> None: ...
    def next_message(self) -> AisMessage | None: ...
    def __iter__(self) -> _AisIterator: ...
    def iter(self, strict: bool = ...) -> _AisIterator:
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
    def remaining(self) -> int: ...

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
    "EpfdType",
    "Eta",
    "ExtendedPositionReportB",
    "HazardCategory",
    "LongPayload",
    "LongRangePositionReport",
    "ManeuverIndicator",
    "NavStatus",
    "Other",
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
    "Timestamp",
    "TurnDirection",
    "Type24BExtent",
]
