"""Type stubs for marlin.nmea — typed NMEA 0183 decoders."""

from __future__ import annotations

from collections.abc import Iterator
from types import TracebackType
from typing import Literal, Union, final

from typing_extensions import TypeAlias

from .. import MarlinError
from ..envelope import ChecksumPolicy, RawSentence
from ..field import FieldState

class Nmea0183DecodeError(MarlinError):
    """A typed NMEA 0183 decode failed for a fault, a structural defect of
    the sentence. A field's value never fails one, it decodes to a
    `FieldState`.

    `variant` says why: `"not_enough_fields"` (the sentence has fewer
    fields than its decoder's floor) or `"wrong_sentence_type"` (a
    sentence decoder such as `decode_gga` was given a sentence of another
    sentence type). `decode`, `decode_with` and `Nmea0183Parser` pick the
    sentence decoder by the sentence type and never raise the second.

    A sentence with both faults raises one of them, picked by the fault
    order of the Rust type:
    <https://docs.rs/marlin-nmea-0183/latest/marlin_nmea_0183/enum.Nmea0183DecodeError.html>
    """

    variant: Literal["not_enough_fields", "wrong_sentence_type"]

@final
class GgaFixQuality:
    """GPS fix quality indicator.

    The sender's own statement of fix quality; `NO_FIX` is a value the
    sender reported. A digit the standard leaves undefined decodes to
    `FieldState.Invalid(digit)` on the message instead of a member here.
    """

    NO_FIX: GgaFixQuality
    GPS_FIX: GgaFixQuality
    DGPS_FIX: GgaFixQuality
    PPS_FIX: GgaFixQuality
    RTK_FIXED: GgaFixQuality
    RTK_FLOAT: GgaFixQuality
    DEAD_RECKONING: GgaFixQuality
    MANUAL_INPUT: GgaFixQuality
    SIMULATOR: GgaFixQuality
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class VtgMode:
    NOT_VALID: VtgMode
    AUTONOMOUS: VtgMode
    DIFFERENTIAL: VtgMode
    ESTIMATED: VtgMode
    MANUAL: VtgMode
    SIMULATOR: VtgMode
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class DataStatus:
    ACTIVE: DataStatus
    VOID: DataStatus
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class RmcNavStatus:
    SAFE: RmcNavStatus
    CAUTION: RmcNavStatus
    UNSAFE: RmcNavStatus
    NOT_VALID: RmcNavStatus
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PrdidDialect:
    UNKNOWN: PrdidDialect
    PITCH_ROLL_HEADING: PrdidDialect
    ROLL_PITCH_HEADING: PrdidDialect
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TargetStatus:
    LOST: TargetStatus
    QUERY: TargetStatus
    TRACKING: TargetStatus
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AngleReference:
    TRUE: AngleReference
    RELATIVE: AngleReference
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class DistanceUnits:
    NAUTICAL: DistanceUnits
    KILOMETERS: DistanceUnits
    STATUTE: DistanceUnits
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class AcquisitionType:
    AUTOMATIC: AcquisitionType
    MANUAL: AcquisitionType
    REPORTED: AcquisitionType
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PsxnLayout:
    @staticmethod
    def from_str(s: str) -> PsxnLayout: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class UtcTime:
    def __new__(
        cls, hour: int, minute: int, second: int, millisecond: int
    ) -> UtcTime: ...
    @property
    def hour(self) -> int: ...
    @property
    def minute(self) -> int: ...
    @property
    def second(self) -> int: ...
    @property
    def millisecond(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class UtcDate:
    def __new__(cls, day: int, month: int, year_yy: int) -> UtcDate: ...
    @property
    def day(self) -> int: ...
    @property
    def month(self) -> int: ...
    @property
    def year_yy(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# From `Gga` to `PrdidRollPitchHeading`, every property but `talker` and
# those of `Unknown` is a field state. Such a property returns
# `FieldState[T]`; a constructor that takes it accepts
# `FieldState[T] | T | None` and coerces a bare value to `FieldState.Value`
# and `None` to `FieldState.NotAvailable()`, which is also the default.

@final
class Gga:
    def __new__(
        cls,
        *,
        talker: bytes | None,
        utc_time: FieldState[UtcTime] | UtcTime | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        longitude_deg: FieldState[float] | float | None = None,
        fix_quality: FieldState[GgaFixQuality] | GgaFixQuality | None = None,
        satellites_used: FieldState[int] | int | None = None,
        hdop: FieldState[float] | float | None = None,
        altitude_m: FieldState[float] | float | None = None,
        geoid_separation_m: FieldState[float] | float | None = None,
        dgps_age_s: FieldState[float] | float | None = None,
        dgps_station_id: FieldState[int] | int | None = None,
    ) -> Gga: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def utc_time(self) -> FieldState[UtcTime]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def fix_quality(self) -> FieldState[GgaFixQuality]: ...
    @property
    def satellites_used(self) -> FieldState[int]: ...
    @property
    def hdop(self) -> FieldState[float]: ...
    @property
    def altitude_m(self) -> FieldState[float]: ...
    @property
    def geoid_separation_m(self) -> FieldState[float]: ...
    @property
    def dgps_age_s(self) -> FieldState[float]: ...
    @property
    def dgps_station_id(self) -> FieldState[int]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Vtg:
    def __new__(
        cls,
        *,
        talker: bytes | None,
        course_true_deg: FieldState[float] | float | None = None,
        course_magnetic_deg: FieldState[float] | float | None = None,
        speed_kn: FieldState[float] | float | None = None,
        speed_kmh: FieldState[float] | float | None = None,
        mode: FieldState[VtgMode] | VtgMode | None = None,
    ) -> Vtg: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def course_true_deg(self) -> FieldState[float]: ...
    @property
    def course_magnetic_deg(self) -> FieldState[float]: ...
    @property
    def speed_kn(self) -> FieldState[float]: ...
    @property
    def speed_kmh(self) -> FieldState[float]: ...
    @property
    def mode(self) -> FieldState[VtgMode]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Hdt:
    def __new__(
        cls,
        *,
        talker: bytes | None,
        heading_true_deg: FieldState[float] | float | None = None,
    ) -> Hdt: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def heading_true_deg(self) -> FieldState[float]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Hdg:
    def __new__(
        cls,
        *,
        talker: bytes | None,
        heading_magnetic_deg: FieldState[float] | float | None = None,
        deviation_deg: FieldState[float] | float | None = None,
        variation_deg: FieldState[float] | float | None = None,
    ) -> Hdg: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def heading_magnetic_deg(self) -> FieldState[float]: ...
    @property
    def deviation_deg(self) -> FieldState[float]: ...
    @property
    def variation_deg(self) -> FieldState[float]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Ttm:
    @property
    def talker(self) -> bytes | None: ...
    @property
    def target_number(self) -> FieldState[int]: ...
    @property
    def distance(self) -> FieldState[float]: ...
    @property
    def bearing_deg(self) -> FieldState[float]: ...
    @property
    def bearing_reference(self) -> FieldState[AngleReference]: ...
    @property
    def speed(self) -> FieldState[float]: ...
    @property
    def course_deg(self) -> FieldState[float]: ...
    @property
    def course_reference(self) -> FieldState[AngleReference]: ...
    @property
    def cpa(self) -> FieldState[float]: ...
    @property
    def tcpa_min(self) -> FieldState[float]: ...
    @property
    def units(self) -> FieldState[DistanceUnits]: ...
    @property
    def name(self) -> FieldState[str]: ...
    @property
    def status(self) -> FieldState[TargetStatus]: ...
    @property
    def reference_target(self) -> FieldState[bool]: ...
    @property
    def utc_time(self) -> FieldState[UtcTime]: ...
    @property
    def acquisition(self) -> FieldState[AcquisitionType]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Tll:
    @property
    def talker(self) -> bytes | None: ...
    @property
    def target_number(self) -> FieldState[int]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def name(self) -> FieldState[str]: ...
    @property
    def utc_time(self) -> FieldState[UtcTime]: ...
    @property
    def status(self) -> FieldState[TargetStatus]: ...
    @property
    def reference_target(self) -> FieldState[bool]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Rmc:
    def __new__(
        cls,
        *,
        talker: bytes | None,
        utc_time: FieldState[UtcTime] | UtcTime | None = None,
        status: FieldState[DataStatus] | DataStatus | None = None,
        latitude_deg: FieldState[float] | float | None = None,
        longitude_deg: FieldState[float] | float | None = None,
        speed_kn: FieldState[float] | float | None = None,
        course_true_deg: FieldState[float] | float | None = None,
        utc_date: FieldState[UtcDate] | UtcDate | None = None,
        magnetic_variation_deg: FieldState[float] | float | None = None,
        mode: FieldState[VtgMode] | VtgMode | None = None,
        nav_status: FieldState[RmcNavStatus] | RmcNavStatus | None = None,
    ) -> Rmc: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def utc_time(self) -> FieldState[UtcTime]: ...
    @property
    def status(self) -> FieldState[DataStatus]: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def speed_kn(self) -> FieldState[float]: ...
    @property
    def course_true_deg(self) -> FieldState[float]: ...
    @property
    def utc_date(self) -> FieldState[UtcDate]: ...
    @property
    def magnetic_variation_deg(self) -> FieldState[float]: ...
    @property
    def mode(self) -> FieldState[VtgMode]: ...
    @property
    def nav_status(self) -> FieldState[RmcNavStatus]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Gll:
    def __new__(
        cls,
        *,
        talker: bytes | None,
        latitude_deg: FieldState[float] | float | None = None,
        longitude_deg: FieldState[float] | float | None = None,
        utc_time: FieldState[UtcTime] | UtcTime | None = None,
        status: FieldState[DataStatus] | DataStatus | None = None,
        mode: FieldState[VtgMode] | VtgMode | None = None,
    ) -> Gll: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def latitude_deg(self) -> FieldState[float]: ...
    @property
    def longitude_deg(self) -> FieldState[float]: ...
    @property
    def utc_time(self) -> FieldState[UtcTime]: ...
    @property
    def status(self) -> FieldState[DataStatus]: ...
    @property
    def mode(self) -> FieldState[VtgMode]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Unknown:
    def __new__(
        cls, *, talker: bytes | None, sentence_type: str
    ) -> Unknown: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def sentence_type(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Psxn:
    def __new__(
        cls,
        *,
        id: FieldState[int] | int | None = None,
        token: FieldState[bytes] | bytes | None = None,
        roll_deg: FieldState[float] | float | None = None,
        pitch_deg: FieldState[float] | float | None = None,
        heave_m: FieldState[float] | float | None = None,
    ) -> Psxn: ...
    @property
    def id(self) -> FieldState[int]: ...
    @property
    def token(self) -> FieldState[bytes]: ...
    @property
    def roll_deg(self) -> FieldState[float]: ...
    @property
    def pitch_deg(self) -> FieldState[float]: ...
    @property
    def heave_m(self) -> FieldState[float]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PrdidPitchRollHeading:
    def __new__(
        cls,
        *,
        pitch_deg: FieldState[float] | float | None = None,
        roll_deg: FieldState[float] | float | None = None,
        heading_deg: FieldState[float] | float | None = None,
    ) -> PrdidPitchRollHeading: ...
    @property
    def pitch_deg(self) -> FieldState[float]: ...
    @property
    def roll_deg(self) -> FieldState[float]: ...
    @property
    def heading_deg(self) -> FieldState[float]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PrdidRollPitchHeading:
    def __new__(
        cls,
        *,
        roll_deg: FieldState[float] | float | None = None,
        pitch_deg: FieldState[float] | float | None = None,
        heading_deg: FieldState[float] | float | None = None,
    ) -> PrdidRollPitchHeading: ...
    @property
    def roll_deg(self) -> FieldState[float]: ...
    @property
    def pitch_deg(self) -> FieldState[float]: ...
    @property
    def heading_deg(self) -> FieldState[float]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class PrdidRaw:
    def __new__(cls, *, fields: list[bytes]) -> PrdidRaw: ...
    @property
    def fields(self) -> tuple[bytes, ...]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# The strings `Prdid.variant` returns, one for each class of `body`.
PrdidVariant: TypeAlias = Literal["pitch_roll_heading", "roll_pitch_heading", "raw"]

@final
class Prdid:
    @staticmethod
    def pitch_roll_heading(
        *,
        pitch_deg: FieldState[float] | float | None = None,
        roll_deg: FieldState[float] | float | None = None,
        heading_deg: FieldState[float] | float | None = None,
    ) -> Prdid: ...
    @staticmethod
    def roll_pitch_heading(
        *,
        roll_deg: FieldState[float] | float | None = None,
        pitch_deg: FieldState[float] | float | None = None,
        heading_deg: FieldState[float] | float | None = None,
    ) -> Prdid: ...
    @staticmethod
    def raw(*, fields: list[bytes]) -> Prdid: ...
    @property
    def variant(self) -> PrdidVariant: ...
    @property
    def body(
        self,
    ) -> PrdidPitchRollHeading | PrdidRollPitchHeading | PrdidRaw: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# A later version can add a class.
Nmea0183Message: TypeAlias = Union[
    Gga, Gll, Hdt, Rmc, Vtg, Hdg, Ttm, Tll, Psxn, Prdid, Unknown
]

@final
class DecodeOptions:
    def __new__(cls) -> DecodeOptions: ...
    def with_psxn_layout(self, layout: PsxnLayout) -> DecodeOptions: ...
    def with_prdid_dialect(self, dialect: PrdidDialect) -> DecodeOptions: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Nmea0183Parser:
    """Typed NMEA 0183 parser: wraps a sentence source and yields typed
    messages. Built with `streaming()` or `one_shot()`; both take
    `DecodeOptions`, and the keyword argument `checksum`, the checksum
    policy of the parser, which is
    `marlin.envelope.ChecksumPolicy.REQUIRED` unless given. `streaming()`
    takes the keyword argument `max_line_len` too: the maximum line
    length in bytes, as for `marlin.envelope.StreamingParser`."""

    @staticmethod
    def one_shot(
        options: DecodeOptions | None = None,
        *,
        checksum: ChecksumPolicy = ...,
    ) -> Nmea0183Parser: ...
    @staticmethod
    def streaming(
        options: DecodeOptions | None = None,
        *,
        max_line_len: int = 4096,
        checksum: ChecksumPolicy = ...,
    ) -> Nmea0183Parser: ...
    def feed(self, data: bytes) -> None: ...
    def next_message(self) -> Nmea0183Message | None: ...
    def __iter__(self) -> Iterator[Nmea0183Message]: ...
    def iter(self, strict: bool = False) -> Iterator[Nmea0183Message]:
        """Iterate over the messages. Lenient iteration, the default and what
        `for msg in parser` does, skips a `MarlinError` and raises any
        other exception. Strict iteration (`strict=True`) raises the
        `MarlinError` too."""
    def __enter__(self) -> Nmea0183Parser: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_val: BaseException | None,
        exc_tb: TracebackType | None,
    ) -> Literal[False]: ...

def decode(raw: RawSentence) -> Nmea0183Message:
    """Decode a sentence into the message of its sentence type.

    The sentence type alone picks the sentence decoder: the talker is kept
    on the message and not read. A sentence type the module does not
    decode returns an `Unknown`. Decodes with the default `DecodeOptions`;
    `decode_with` takes others.

    Raises `Nmea0183DecodeError` for a sentence with fewer fields than the
    floor of its decoder.
    """

def decode_with(raw: RawSentence, options: DecodeOptions) -> Nmea0183Message:
    """Decode a sentence as `decode` does, with `options` for the sentences
    whose layout the bytes do not settle: the PSXN layout and the PRDID
    dialect.

    Raises `Nmea0183DecodeError` for a sentence with fewer fields than the
    floor of its decoder.
    """

def decode_gga(raw: RawSentence) -> Gga:
    """Decode a GGA sentence into a `Gga`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_gll(raw: RawSentence) -> Gll:
    """Decode a GLL sentence into a `Gll`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_vtg(raw: RawSentence) -> Vtg:
    """Decode a VTG sentence into a `Vtg`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_hdt(raw: RawSentence) -> Hdt:
    """Decode an HDT sentence into an `Hdt`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_hdg(raw: RawSentence) -> Hdg:
    """Decode an HDG sentence into an `Hdg`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_ttm(raw: RawSentence) -> Ttm:
    """Decode a TTM sentence into a `Ttm`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_tll(raw: RawSentence) -> Tll:
    """Decode a TLL sentence into a `Tll`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_rmc(raw: RawSentence) -> Rmc:
    """Decode an RMC sentence into an `Rmc`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_psxn(raw: RawSentence, layout: PsxnLayout) -> Psxn:
    """Decode a PSXN sentence into a `Psxn`, reading its data fields by
    `layout`.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

def decode_prdid(raw: RawSentence, dialect: PrdidDialect) -> Prdid:
    """Decode a PRDID sentence into a `Prdid`, reading its fields by
    `dialect`. `PrdidDialect.UNKNOWN` keeps the fields as sent and has no
    floor.

    Raises `Nmea0183DecodeError` for a sentence of another sentence type,
    and for one with fewer fields than the decoder's floor; its `variant`
    says which.
    """

__all__ = [
    "AcquisitionType",
    "AngleReference",
    "DataStatus",
    "DecodeOptions",
    "DistanceUnits",
    "Gga",
    "GgaFixQuality",
    "Gll",
    "Hdg",
    "Hdt",
    "Nmea0183DecodeError",
    "Nmea0183Message",
    "Nmea0183Parser",
    "Prdid",
    "PrdidDialect",
    "PrdidPitchRollHeading",
    "PrdidRaw",
    "PrdidRollPitchHeading",
    "PrdidVariant",
    "Psxn",
    "PsxnLayout",
    "Rmc",
    "RmcNavStatus",
    "TargetStatus",
    "Tll",
    "Ttm",
    "Unknown",
    "UtcDate",
    "UtcTime",
    "Vtg",
    "VtgMode",
    "decode",
    "decode_gga",
    "decode_gll",
    "decode_hdg",
    "decode_hdt",
    "decode_prdid",
    "decode_psxn",
    "decode_rmc",
    "decode_tll",
    "decode_ttm",
    "decode_vtg",
    "decode_with",
]
