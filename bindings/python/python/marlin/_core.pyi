"""Type stubs for the `marlin._core` extension module.

Private. The public stubs live beside each package `__init__.py`; the
submodules are `Any` here so those re-export files type-check.
"""

from typing import Any

__version__: str

class MarlinError(Exception): ...
class EnvelopeError(MarlinError):
    variant: str

class EnvelopeGroupError(MarlinError):
    variant: str
    total: int | None
    max_lines: int | None

class Nmea0183DecodeError(MarlinError): ...
class AisError(MarlinError): ...
class ReassemblyError(AisError): ...
class PartialDiscardedError(ReassemblyError):
    partial: Any

class GroupDiscardedError(AisError):
    group: Any

class PayloadBelowFloorError(AisError):
    msg_type: int
    floor_bits: int
    total_bits: int

class KlvError(MarlinError):
    variant: str

class KlvDecodeError(KlvError): ...
class KlvEncodeError(KlvError):
    tag: int
    kind: str | None

class KlvSplitError(KlvError):
    offset: int
    count: int

envelope: Any
field: Any
nmea: Any
ais: Any
klv: Any
