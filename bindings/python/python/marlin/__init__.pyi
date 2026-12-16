"""Type stubs for marlin — NMEA 0183 and AIS parsers and a MISB ST 0601 KLV codec (Rust-backed)."""

__version__: str

class MarlinError(Exception): ...

__all__ = ["__version__", "MarlinError"]
