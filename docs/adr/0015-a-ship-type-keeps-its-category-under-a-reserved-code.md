# A ship type keeps its category under a reserved code

Through 0.3.0 `ship_type` on Types 5, 19 and 24 Part B was
`FieldState<u8>`: 0 was not available and every other code a value,
because the crate claimed no knowledge of the ship type table of ITU-R
M.1371. That left two costs. A reserved code was the invalid state on
every other coded field and a value on this one. And a client that
wanted the ship category kept its own copy of the table.

The table is Table 51 of ITU-R M.1371-6, which extends Table 53 of
edition 5. It lists the codes 1 to 99 in ten groups, one per first
digit, each under a heading: 0 special purpose ship, 1 support vessel,
2 wing-in-ground vessel, 3 special craft, 4 high-speed craft, 5 special
craft, 6 passenger ships, 7 cargo ships, 8 tankers, 9 other types of
ship. In eight of the groups one code says "no additional information",
and the others add detail: a hazard category (second digit 1 to 4 in
groups 2, 4, 6, 7, 8 and 9: the IMO categories X, Y, Z and OS) or a
ship subtype, such as an ice breaker, a cruise ship or a container
ship. In the two "special craft" groups each code is assigned by
itself. Some codes are reserved: 08, 10, 15, 16, 25 to 28, 47, 48, 68,
87, 88 and 95 to 98. Above the table, 100 to 199 are for regional use
and 200 to 255 are reserved.

From 0.4.0 the field is `FieldState<ShipType>`, and three rules place a
code:

- 0 is not available, as before.
- 100 to 255 are invalid with the raw code. A regional code is not a
  sender's mistake, but the decoder cannot give it a meaning, and the
  invalid state keeps the code for a client that can.
- Every code from 1 to 99 is a value, the reserved ones included: 87 is
  a tanker and 8 a special purpose ship, with no hazard category and no
  ship subtype stated.

`ShipType` is opaque and holds the code. `code()` returns it.
`category()` returns the `ShipCategory`: the group where the group has
a "no additional information" code, and the code's own meaning in the
two "special craft" groups, where 56 and 57 share one. That is 27
variants. `hazard()` returns the `HazardCategory` and `subtype()` the
`ShipSubtype`, one variant per code that names a ship subtype; a code
states one of the two or neither. `ShipType::from_code` builds a ship
type and returns `None` where the decoder would not produce a value.
The three enums are `#[non_exhaustive]`, because a revision of the
recommendation can assign a reserved code.

The third rule departs from the one every other coded field follows,
where a reserved code is the invalid state. A reserved code takes
nothing from the meaning of its group, and a client that sorts vessels
by ship category reads the group alone. The recommendation's own
history bears this out. Edition 5 reserved second digits 5 to 8 in six
groups, and edition 6 assigned eleven of those codes, each to a ship
subtype of its group: 85 became a tanker that carries nothing hazardous
and 75 a bulk carrier. A decoder that kept the category needed no
change to stay right about them.

The same reasoning sets what a ship category is. A cruise ship (65) is
`Passenger` with the ship subtype `CruiseShip`, not a category of its
own, so a client that matches `Passenger` keeps matching when an
edition gives a reserved code a ship subtype.

Every ship type is read against this one table, whatever edition the
station declares. Only Type 5 carries the version indicator. Edition 6
moves no code that edition 5 assigned to another group; it rewords a
few rows, so that 33 is a dredger where it was a ship engaged in
dredging or underwater operations.

Consequences: the crate does not tell "all ships of this type" (a
second digit of 0) from "no additional information" (9). Both read as
no hazard category and no ship subtype, as a reserved code does, and
the three differ only through `code()`. No client was found that needs
the difference as a type. Every other field of the crate is read
against edition 6 as well
([ADR-0021](0021-marlin-ais-reads-every-station-against-one-edition.md)).

## Considered options

- A reserved code invalid, as on the other coded fields. It discards
  the ship category the group does give, so a client that wants it
  reads the raw code out of the invalid state and applies the table
  itself, which is the cost the type exists to remove.
- One ship category per row of the table (`CruiseShip`, `IceBreaker`). A
  match on `Passenger` would then miss a cruise ship and fall to its
  wildcard arm with no warning, each time an edition names a ship
  subtype.
- One enum with a payload, such as `Tanker(..)`. With 87 a value the
  payload needs a variant for a reserved code, and no enum in these
  crates has had one since 0.3.0, when a reserved code became the
  invalid state of its field. Without the variant the code is lost.
- A table per edition, chosen by the version indicator. Types 19 and 24
  Part B have no indicator to choose by.
- The raw `u8`, with the two costs above.
- `TryFrom<u8>` in place of `from_code`, the answer of the Rust API
  guidelines (C-CONV-TRAITS) for a conversion that can fail. Its error
  type would say only that the code is not a ship type, and the trait
  can be added without a break.
