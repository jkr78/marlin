# A binding class compares and hashes by what it holds

Until 0.4.0 the binding class of a message compared by identity:
`Gga(b"GP") == Gga(b"GP")` was false, though the class is frozen, the
Rust struct behind it has `PartialEq`, and its dataclass mirror compared
by value. The value types (`Eta`, `Dimensions`, `UtcTime`), the coded
enums, the sum types and the classes of `marlin.envelope` already
compared and hashed by value, so 27 classes stood apart for no reason
that was written down. From 0.4.0 one rule covers them all:

- A binding class compares by what it holds, unless it is a parser, an
  iterator or a tool (`BitReader`, `TagBlockGroupAssembler`): two of
  those are never the same thing, however alike. Equal is the
  `PartialEq` of the Rust type: the same class, and every property
  equal. `PsxnLayout` and `DecodeOptions` are under the rule too, so it
  has no list of exceptions among the classes that hold data.
- A frozen class hashes by value. The other choice was `==` with no
  hash, since a message holds floats. Python hashes a float, the
  dataclass mirrors hash, and every class that compared before 0.4.0
  hashed, so a frozen message that could not stand in a `set` would
  have been the odd one. Keeping the identity hash beside a `==` by
  value was never open: equal objects must hash alike.
- `St0601` has setters, so it compares by what it holds and has no
  hash, as a `list` or a dataclass that is not frozen. A hash by value
  would change while a `set` held the object.
- A binding object never equals its dataclass mirror, in either order.
  They are two classes, and a caller converts with `to_dataclass`
  before comparing.
- A float compares as IEEE 754 has it and as Python does: `0.0` equals
  `-0.0`, and a message that holds a NaN is unequal to every message,
  itself included. Such a message has no stable hash either: Python
  hashes a NaN by the identity of the float object, and each read of a
  property makes a new one, so a `set` or a `dict` does not find the
  message again, though a `list` does. No decoder yields a NaN (NMEA
  0183 text that spells one is invalid, and AIS and ST 0601 scale
  integers), so only an object built by hand can hold one, and no
  constructor rejects it. A dataclass mirror differs here: it keeps
  the one float object, so a mirror that holds a NaN equals itself and
  its hash is stable.
- `AisMessage` compares its four properties, `type_tag` among them: a
  Type 1 and a Type 2 over equal bodies are unequal messages.
  `TaggedAisMessage` compares its message and its TAG blocks, so one
  report heard through two receivers is two unequal tagged messages
  whose `message` is equal, which is why the TAG blocks stand beside
  the message (ADR-0022).

`==` is derived on the binding struct, so a field added later is
compared without a line written for it. Where every field has a Rust
`Hash` the hash is derived too, as it was for `Eta` and `Dimensions`.
Elsewhere it is Python's hash of the tuple of the properties, read
through the list of names that the `repr()` prints: Rust has no `Hash`
for a float, and Python's hash already gives `0.0` and `-0.0` one
value. A `Hash` written by hand for each of some twenty classes would
have had to restate that for every float field.

Consequences: a `set` or a `dict` keyed by messages holds equal
messages once, where it held every object; `hash()` of a `St0601`
raises `TypeError`, where it gave the identity hash; and an
`AisMessage` built by hand around a body that has no hash has none
either. A test walks every public binding class and holds it to the
rule, with the classes that keep identity listed by name and reason,
so a class exported later cannot stand apart unnoticed.
