# A Python constructor checks the kind of an argument, not the range of its wire field

Many classes of the Python bindings have a constructor, so that a
message can be built without bytes to decode. Until 0.4.0 the rule for
one was a sentence: it does not validate beyond the Rust type of the
argument. `AisMessage` showed where that fell short. To Rust its `body`
is any Python object, so the constructor took a string as the body, and
it took `"type1"` over a `StaticDataB24A`. Rust cannot build either:
there the type tag is the variant of the enum that holds the body. A
caller that matched `type_tag` and then read a property of the body got
an `AttributeError` far from the constructor, and `to_dataclass` had a
check of its own for the body. From 0.4.0:

- A constructor checks that each argument is of its kind. The kind is
  what the Rust type holds, and the class where the Rust type holds
  anything: `AisMessage` raises `TypeError` for a `body` that is no
  instance of a body class. A closed set is a kind: a string outside
  `TypeTag` or `ClockMode` and a code outside the ship type table raise
  `ValueError`. So is a shape the Rust type fixes: a talker is two
  bytes.
- Where one argument decides the kind of another, the constructor
  checks the two together. `AisMessage` raises `ValueError` for a type
  tag that the class of its body does not take: a `PositionReportA`
  takes `"type1"`, `"type2"` or `"type3"`, and every other body class
  takes one type tag.
- A constructor does not check a number against the range of its wire
  field. `AisMessage` takes a repeat indicator of 200,
  `PositionReportA` an MMSI above 30 bits, `Eta` a month of 99 and
  `UtcTime` an hour of 99. A setter of `St0601` takes a latitude of 999
  in the same way. A number that the Rust integer cannot hold is the
  `OverflowError` of the conversion.
- A dataclass mirror checks nothing.

A range belongs to an encoding, and it is held where a value is
encoded: `marlin.klv.encode` raises `KlvEncodeError` for that latitude.
AIS and NMEA 0183 have no encoder here, so nothing puts such a number
on a wire.

## Considered options

- **Check the ranges too**, a `ValueError` for a repeat indicator above
  3 and for each number like it. Not chosen: a number out of range is
  read back as it was given, and nothing is known to go wrong for it. A
  check on the repeat indicator alone would be an exception nobody
  could state as a rule, and a check on every number is work no
  consumer has asked for. A consumer's bug traced to a number built out
  of range is the reason to look at this again.
- **Check the message type an `Other` body holds**, so that
  `Other(msg_type=1)` under `"other"` raises: no parser yields it. Not
  chosen: the message types that are not decoded become fewer in a
  minor version, so `Other(msg_type=4)` would build in one release and
  raise in the next.
- **Derive the type tag from the body**, with `type_tag` optional. Not
  chosen: a `PositionReportA` would still need it, one message would
  have two spellings, and the arguments would change order.
- **Factories in place of the constructor**, as `Prdid` has. Not
  chosen: each `Prdid` variant has a class of its own, while Types 1, 2
  and 3 share one, so there would be eleven factories and no
  constructor.
- **Overloads in the stub** that pair each body class with its type
  tags, so that a type checker reports a wrong pair. Not chosen: they
  reject `AisMessage(not m.is_own_ship, m.type_tag, m.body)`, which is
  correct, and a fallback overload for it accepts every wrong pair
  again. The pair is checked at runtime only.

## Consequences

An `AisMessage` built by hand around a value that is no message body, or
with the type tag of another body class, raises in the constructor,
where it built before. `to_dataclass` has no check for the body. A
message built by hand can still hold a number that no decoder yields,
and its dataclass mirror carries it. Checking a range later is a
breaking change. A message from a parser is unchanged. A body class is
listed once in the bindings with its type tags, and a test holds that
list to what a parser yields.
