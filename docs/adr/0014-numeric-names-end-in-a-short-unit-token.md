# Numeric names end in a short unit token

Until 0.4.0 the three decoders named their numbers three ways. AIS had
`latitude_deg` next to `speed_over_ground` and `true_heading`. KLV
spelled the unit out (`sensor_latitude_degrees`, `slant_range_meters`).
0183 had `speed_knots` next to `course_true_deg`. A caller could not
tell a field's unit from its name, and the same unit had two spellings
in one program that used two of the crates.

From 0.4.0 a public field, getter or parameter whose type is a primitive
number, inside a `FieldState` or not, and whose value is in one fixed
unit ends in the token of that unit:

| Unit | Token |
|---|---|
| degrees | `_deg` |
| metres | `_m` |
| knots | `_kn` |
| kilometres per hour | `_kmh` |
| metres per second | `_mps` |
| seconds | `_s` |
| minutes | `_min` |
| milliseconds | `_ms` |
| microseconds | `_us` |

A unit that is not in the table takes its SI or ISO symbol in lowercase,
and a rate takes the run-together form in common use, as `kmh` and `mps`
do. Minutes are `_min` so that `_m` is only ever metres.

The token is the last word of the name. The words before it are not
this rule's to change, and they differ between the crates:
`true_heading_deg` in AIS, the name ITU-R M.1371 gives the field, and
`heading_true_deg` in 0183, where the sentence gives the heading and
then its reference. The convention fixes the unit and where it stands.
One word order across the standards would trade each standard's own
name for a made-up one.

No token goes on:

- a value whose type says what it is: `Timestamp`, `UtcTime`, `UtcDate`,
  `RateOfTurn`;
- a name that is itself the unit: `hour`, `minute`, `second`;
- a number with no unit: `hdop`, `mmsi`;
- a count, of bits and bytes as of anything else: `fill_bits`,
  `total_bits`, `satellites_used`, a buffer size;
- a value whose unit is not fixed when the crate is compiled: the TTM
  `distance`, `speed` and `cpa`, which are in the unit the sentence's
  own `units` field gives, and `TagBlock::unix_time`, which senders
  write in seconds or in milliseconds.

A name with a token is a promise about the value: a field that has one
holds that unit on every path. PSXN tested it. Its layout had a flag
that left the angles unconverted, so `roll_deg` and `pitch_deg` could
hold radians. The flag now names the unit of the direct roll and pitch
data fields, `angles_in_degrees`, and the decoder returns degrees
whatever it is set to; an angle recovered from a sine-encoded data
field is converted either way.

The Python bindings use the same names as Rust. In KLV the unit string
of a `TagInfo` is the token, so for a tag that has a unit its base name,
an underscore and the unit give the name of its `St0601` field.

Nothing checks the rule for AIS and 0183, where no table lists the
fields; it is a review rule. The KLV tag table has a test.

## Considered options

- A newtype for each unit (`Degrees(f64)`, `Knots(f32)`), the answer of
  the Rust API guidelines (C-NEWTYPE). It stops a caller passing one
  unit where another is wanted. These crates return quantities and take
  almost none, so there is little to pass wrongly, and every such field
  would be a `FieldState` around a second wrapper, in Rust and again in
  Python.
- Spelled-out words (`_degrees`, `_meters`), which need no table to
  read and are what `f64::to_degrees` does. The short tokens for degrees
  and metres were already on 45 fields against 19, the callers' own
  code uses them, and the long form adds four or five characters to
  names that are already long (`course_over_ground_degrees`).
