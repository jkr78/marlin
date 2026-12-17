# An enum that has `code()` carries its codes as discriminants

Five enums of `marlin-ais` name the codes of one wire field:
`NavStatus`, `ManoeuvreIndicator`, `EpfdType`, `AtonType` and
`PositioningStatus`. Each has `code()`, which returns the code a variant
was decoded from. Through 0.3.0 none had explicit discriminants, so the
discriminant of a variant was its position in the enum, and that is the
number a numeric cast gives: `NavStatus::AisSartActive as u8` was 9,
where the code is 14.

A position moves when a variant is added before it, and 0.4.0 adds
variants in the order of their codes. Two are for the navigational
status codes 11 and 12, which 0.3 read as reserved: they stand before
`NavStatus::AisSartActive`, whose cast went from 9 to 11. Four are for
the EPFD codes that edition 6 of ITU-R M.1371 assigned (ADR-0021): they
stand before `EpfdType::InternalGnss`, whose cast went from 8 to 12.
Code that holds such a cast compiles as before and gets another
number. The compiler allows the cast outside the crate, on a
`#[non_exhaustive]` enum too, so the crate cannot withhold it. No
changelog entry said so until `cargo-semver-checks`, run over the
breaks of 0.4.0, reported the two.

From 0.4.0:

- Every variant of an enum that has `code()` has an explicit
  discriminant, and it is the code of the variant.
- `code()` returns the cast, `self as u8`, so the enum states its codes
  once.
- No enum gets a `#[repr]`. The discriminants define the cast; the
  representation stays the compiler's.
- The decoder still reads a code through a `match` (`from_code`,
  `from_u5`). A test for each enum gives the `match` every code a `u8`
  holds and compares the cast of each variant it returns with the
  code.

The Python bindings had the rule already: a binding enum is
int-backed, and the integer of each member of these five is its code.

Consequences: with 0.4.0 the cast of every variant of `EpfdType`,
`ManoeuvreIndicator` and `PositioningStatus` changes, and that of
`NavStatus::AisSartActive`. `EpfdType::Gps as u8` was 0 and is 1, and
`PositioningStatus::ManualInput as u8` was 0 and is 61. A cast of an
`AtonType` is unchanged, since its 32 codes are 0 to 31 in order. A
variant added for a code that a later edition assigns takes that code
and moves no other. A discriminant of one of these enums that changes
is then a code that changes, and `cargo-semver-checks` reports it.

The other public fieldless enums keep implicit discriminants. None
has `code()`. Some name no numeric code of their own: a 0183 status is
a letter, `DiscardCause` is not on the wire, and a `ShipCategory` is
read from the ship type, which holds the code. The others stand in the
order of their codes from 0 with none left out, as the one bit of
`TransmitPower` and the two bits of `AisVersion` do. A cast of one of
them gives a position, to which the crate gives no meaning, and a
variant added before another moves it; `cargo-semver-checks` reports
that. The rule reaches one of them when it gains `code()`.

A variant added without a discriminant compiles and takes the number
after the one before it. No lint reads a discriminant, so that is
checked at review, and the test fails for it once the decoder returns
the variant.

## Considered options

- Leaving the cast without a meaning and saying so in the docs. It
  costs nothing now. The cast still compiles, a caller the docs did
  not reach gets a number that is the code for some variants and not
  for others, and every code a later edition assigns changes it again
  without an error.
- `#[repr(u8)]` as well. It fixes the size of the enum, which no
  caller has asked for. Adding it later breaks no caller, and taking
  it away would.
- Explicit discriminants on every public fieldless enum. One without
  a numeric code has nothing to take them from: they would be the
  positions, written out and made permanent.
- Keeping the `match` in `code()` beside the discriminants. An enum
  would then state its codes twice, with a test as the only thing that
  holds the two equal.
- Deferring it past 0.4.0. A changed discriminant is a breaking
  change that no compiler reports, so it belongs in a release that is
  breaking already; the next one would be 0.5.0.
