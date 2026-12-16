"""marlin — NMEA 0183 and AIS parsers and a MISB ST 0601 KLV codec (Rust-backed).

Submodules:
    marlin.envelope — raw NMEA sentence parsing (any shape).
    marlin.nmea     — typed NMEA 0183 decoders (GGA, GLL, HDG, HDT, RMC,
                      TLL, TTM, VTG, PSXN, PRDID).
    marlin.ais      — typed AIS decoders + multi-sentence reassembly.
    marlin.klv      — MISB ST 0601 KLV encoder and decoder.
    marlin.field    — FieldState, the decoded-field state.
    marlin.dataclasses — frozen dataclass mirrors of the typed messages.
    marlin.aio      — async iteration over an asyncio.StreamReader.

Most users can start with:

    from marlin.envelope import StreamingParser
    p = StreamingParser()
    p.feed(b"...")
    for sentence in p:
        ...
"""

from . import _core

__version__: str = _core.__version__

# Base exception re-exported at the top level.
MarlinError: type[Exception] = _core.MarlinError

__all__ = ["__version__", "MarlinError"]
