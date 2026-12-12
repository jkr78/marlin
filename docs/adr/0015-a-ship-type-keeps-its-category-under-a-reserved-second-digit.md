# A ship type keeps its category under a reserved second digit

Through 0.3.0 `ship_type` on Types 5, 19 and 24 Part B was
`FieldState<u8>`: 0 was not available and every other code a value,
because the crate claimed no knowledge of ITU-R M.1371-5 Table 53. That
left two costs. A reserved code was the invalid state on every other
coded field and a value on this one. And a client that wanted the ship
category kept its own copy of the table.

Table 53 builds a code from two decimal digits. Six first digits give
the ship category by themselves: 2 a wing-in-ground craft, 4 a
high-speed craft, 6 a passenger ship, 7 a cargo ship, 8 a tanker, 9 any
other ship. Under those six the second digit says what the ship carries:
0 is "all ships of this type", 1 to 4 are the IMO hazard or pollutant
categories X, Y, Z and OS, 5 to 8 are reserved and 9 is "no additional
information". First digits 3 and 5 are assigned code by code: 30 to 37
to what a ship is engaged in, 50 to 59 to special craft. First digit 1,
codes 38 and 39, 100 to 199 (regional use) and 200 to 255 are reserved.

From 0.4.0 the field is `FieldState<ShipType>`, and three rules place a
code:

- 0 is not available, as before.
- A code the table gives no ship category is invalid with the raw code:
  1 to 19, 38, 39 and 100 to 255. A regional code is not a sender's
  mistake, but the decoder cannot give it a meaning, and the invalid
  state keeps the code for a client that can.
- Every other code is a value, a reserved second digit included: 85 is
  a tanker whose hazard category is not stated.

`ShipType` is opaque and holds the code. `code()` returns it,
`category()` the `ShipCategory` (one variant per meaning the table
gives, so 31 and 32 are two and 56 and 57 are one), and `hazard()` the
`HazardCategory` when the second digit is 1 to 4 under one of the six
first digits, `None` otherwise. `ShipType::from_code` builds one and
returns `None` where the decoder would not produce a value. Both enums
are `#[non_exhaustive]`, because a revision of the recommendation can
assign a reserved code.

The third rule departs from the one every other coded field follows,
where a reserved code is the invalid state. It was chosen because the
two digits are defined independently: a reserved second digit takes
nothing from the meaning of the first. A client that sorts vessels by
ship category reads the first digit alone, and a tanker that sends 85 is
still a tanker to it. So 85 is a value and 38 is not: the table gives
85's first digit a meaning and gives 38 none.

Consequences: the crate does not tell second digit 0 from second digit
9. Both read `hazard() == None`, as a reserved digit does, and the three
differ only through `code()`. No client was found that needs the
difference as a type.

## Considered options

- The whole field invalid on a reserved second digit, as on the other
  coded fields. It discards the ship category the table does give, so a
  client that wants it reads the raw code out of the invalid state and
  applies the table itself, which is the cost the type exists to remove.
- One enum with a payload, such as `Tanker(..)`. With 85 a value the
  payload needs a variant for a reserved digit, and no enum in these
  crates has had one since 0.3.0, when a reserved code became the
  invalid state of its field. Without the variant the digit is lost, and
  a client can no longer read the code the ship sent.
- The raw `u8`, with the two costs above.
- `TryFrom<u8>` in place of `from_code`, the answer of the Rust API
  guidelines (C-CONV-TRAITS) for a conversion that can fail. Its error
  type would say only that the code is not a ship type, and the trait
  can be added without a break.
