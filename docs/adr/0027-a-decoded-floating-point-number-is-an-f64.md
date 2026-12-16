# A decoded floating-point number is an f64

Until 0.4.0 the decoders held 38 fields and the measured rate of turn as
`f32`: the AIS speeds, courses and draught, and every NMEA 0183 number
that is not a latitude or a longitude. No reason was written down. An
`f32` holds more digits than those fields carry, and Rust prints it
cleanly, so nothing showed until the number was widened: 12.3 kn as an
`f64` is 12.300000190734863, which is unequal to a `12.3` in the
caller's code. Every consumer we know of widens. Python has one float
type, so the bindings widened on each read, and every `repr()` and JSON
dump carried the digits. A Rust consumer of both crates rounded each
field back to its resolution after the widening. From 0.4.0:

- A decoder holds every floating-point number as an `f64` and computes
  it in `f64`. A tenth is the wire integer over 10 and NMEA 0183 text is
  parsed straight to `f64`, so the field is the `f64` nearest the
  decimal on the wire: it equals the caller's `12.3` and prints as
  `12.3` in Rust and in Python.
- A computed number is not rounded: the rate of turn from its square
  law, a PSXN angle from radians or from a sine. It has no wire decimal
  to return to, and how many digits to show is the consumer's choice.

Clippy's `disallowed-types` rejects `f32` in every crate of the
workspace, in the fuzz targets and in the Python bindings. It sees
`f32` where the type is named: a field, a cast, a call such as
`f32::from`. That is how a narrowing would come back, by a field or a
cast copied from older code. It does not see a `1.0_f32` literal, a
`core::f32::consts` path or a doc example, so arithmetic built on one
of those and then widened still passes.

## Considered options

- **Keep `f32` and convert in the Python bindings**, reading each `f32`
  through the shortest decimal that names it. The conversion is sound.
  Run over all 2^32 bit patterns, it gives distinct doubles for
  distinct floats, and narrowing the double gives the `f32` back for
  every value but ±7.038531e-26. Not chosen: it costs about 65 ns on a
  property read of about 60 ns, it leaves the Rust consumers with
  their rounding, any later binding repeats it, and the decoder still
  narrows first, so a GGA altitude above 16 384 m loses its
  millimetre.
- **Leave it**, and say that floats are compared with a tolerance. The
  widened number is exact for the `f32` the decoder held. Not chosen:
  the digits stay in every `repr()` and JSON dump, and the consumers
  were working around them already.

## Consequences

A Rust caller that names `f32` for one of these fields stops compiling,
and a rounding step written to hide the widening can go. No field
grows: a `FieldState<f32>` was 16 bytes already. `RateOfTurn` grows
from 8 bytes to 16, and `PositionReportA` with it. The Python
constructors keep the double they are given, where they narrowed it, so
two messages built from doubles that differ past the seventh digit are
unequal, where they were equal.

On a target with no double-precision FPU the arithmetic of these fields
moves to software. That cost is not measured: no such target is built
in CI. Both crates computed every latitude and longitude in `f64`
already, so no target meets its first `f64` here. A measured cost on
such a target is the reason to look at this again.
