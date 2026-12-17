"""Type stubs for marlin — NMEA 0183 and AIS parsers and a MISB ST 0601 KLV codec (Rust-backed)."""

__version__: str

class MarlinError(Exception):
    """Base class of every exception marlin defines. The bindings raise a
    subclass, never this class itself; catch it to handle them all.
    Lenient iteration over a parser or over `marlin.klv.packets` skips it,
    and strict iteration raises it.

    A `RuntimeError` that names an unsupported variant is not one: it
    reports a bug in the bindings, never bad input."""

__all__ = ["__version__", "MarlinError"]
