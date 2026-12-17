# A binding class that can grow takes its fields by keyword

Until 0.4.0 the constructor of every binding class took its arguments
in position or by keyword, in the order of the Rust fields. A field
that a later version adds stands where the wire has it, so it moves
every positional argument after it. 0.4.0 does that in four
signatures: `transmit_power` stands before `raim` in `PositionReportA`
and before `class_b_cs_flag` in `PositionReportB`, `label` after `name`
in `AidToNavigationReport`, and `manufacturer_id` after `vendor_id` in
`StaticDataB24B`. Where the neighbours have one type the old call does
not fail: it builds another message. Rust has had an answer since
ADR-0013, where a struct that can grow is `#[non_exhaustive]` and one
more field breaks no caller. The Python classes had none. From 0.4.0:

- The binding class of a message takes every argument of its
  constructor by keyword only: a body class, `AisMessage`, a class of
  `marlin.nmea` that holds a decoded sentence or the body of one, and
  `St0601`. The line is the one ADR-0013 draws: all but two of these
  bind a struct that is `#[non_exhaustive]`. The number of fields plays
  no part: `Hdt` has two and takes both by keyword.
- `Other` and `PrdidRaw` are the two. Each binds a variant of a
  non-exhaustive enum, and the variant is not marked itself. They are
  bodies among bodies, so they follow the rest: a caller has one rule,
  that a message is built by keyword, and the choice costs nothing to
  take back.
- The three factories of `Prdid` take the fields of its bodies and
  follow them: `Prdid.raw(fields=[...])`.
- A value type keeps its positional arguments: `UtcTime`, `UtcDate`,
  `Dimensions`, `Eta` and `ManufacturerId` are complete by what they
  are. So do `ShipType`, which takes one code, and `BitReader`, a tool.
  A variant class takes its payload in position, as its
  `__match_args__` says (ADR-0009).
- A required argument is keyword-only too: `Hdt(talker=b"HE")`,
  `AisMessage(is_own_ship=False, type_tag="type1", body=body)`,
  `St0601(timestamp_us=0)`. The call then reads as the `repr()` of the
  object prints.
- A dataclass mirror follows its binding class and is `kw_only`. That
  includes the mirrors of `Ttm`, `Tll`, `Prdid`, `RawSentence` and
  `TagBlock`, whose binding classes have no constructor and whose Rust
  types can grow. Its `__match_args__` is then empty, so a class
  pattern names the fields it reads, `case Hdt(talker=t)`. The binding
  class of a message never had `__match_args__`.
- A field added after 0.4.0 has a default. In a constructor that is
  what every keyword but the required ones has today. In a dataclass
  mirror it is the same value in the mirror's form, where today only
  `repeat_indicator` of `AisMessage` has one. Without it a mirror
  built by hand would raise for the field it does not name, keywords
  or not.
- A name is stable and a position is not. A new field stands where the
  wire has it, in the signature, in the `repr()`, in
  `dataclasses.fields()` and in `dataclasses.astuple()`.

## Considered options

- **Required arguments in position**, as `St0601::new(timestamp_us)`
  has it in Rust: `Hdt(b"HE", heading_true_deg=12.5)`,
  `AisMessage(True, "type1", body)`. Not chosen: the positional prefix
  is then fixed for good, a bare `True` says nothing at the call, and
  the rule has two halves.
- **Keyword-only for the value types too.** Not chosen: none can gain
  a field, a caller builds one far more often than a message, and
  `UtcTime(9, 27, 50, 0)` reads as `datetime.time(9, 27, 50)` does.
- **A hand-written `__match_args__` on the mirrors**, to keep
  `case Hdt(talker, heading)`. Not chosen: a positional pattern moves
  with an added field as a positional call does, and matches the wrong
  field without an error.
- **A default on every mirror field now**, or on none ever. The first
  is some two hundred defaults to hold to the constructors for a
  mirror nobody has asked to build empty. The second breaks a
  hand-built mirror with each added field, which is what the keywords
  are there to prevent.
- **A release that only warns.** Not chosen: 0.4.0 already moves the
  positional arguments of four classes, so a caller changes its call
  sites once.

## Consequences

A positional argument to one of these constructors or factories raises
`TypeError`, and the stubs make a type checker report the call. A
dataclass mirror built by position raises the same way, and so does a
positional class pattern on one, where it matched. A default on a
mirror field other than `repeat_indicator` says that the field was
added after 0.4.0.

The choice is not symmetric, as in ADR-0013: taking positional
arguments again breaks no caller, and taking them away is a breaking
release. A test holds the line from the other side: a constructor or a
static factory of a public binding class takes keywords alone unless
it is on the test's list of the positional ones, so a new class makes
the choice where it is added.
