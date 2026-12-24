# A 0183 number is a value only beside its defined field

Through 0.3.0 `marlin-nmea-0183` required the letter after seven
numbers and never read it. `$HEHDT,123.4,M` gave a true heading of
123.4, as `$HEHDT,123.4,T` and `$HEHDT,123.4,` did, and a GGA altitude
of `545.4,F` was 545.4 in `altitude_m`.

NMEA 0183 version 3.01 and IEC 61162-1:2007, the editions read for
this decision, call such a letter a defined field: "Some fields are
specified to contain pre-defined constants, most often alpha
characters." The sentence definition writes the letter itself:
`$--HDT,x.x,T`, `$--VTG,x.x,T,x.x,M,x.x,N,x.x,K,a` and, after the
altitude and after the geoidal separation of GGA, `M`. A "fixed field"
is something else there, a field of fixed length. Both standards say a
listener "shall use only correct sentences", and neither says what it
does with a defined field that holds another character. The test that
IEC gives for a device that sends GGA expects `M` "also when value at
the EUT not shown in metres".

A value is what the wire gave a meaning to (ADR-0008), and `123.4,M`
in an HDT has two readings: a true heading with a wrong letter, or a
magnetic heading in the wrong sentence. The name of the field makes
the claim the decoder's own (ADR-0014): `altitude_m` beside an `F`
says metres where the wire says feet. The decoder does not pick a
reading, as it does not for a magnitude with a sign beside its letter
or for a heading of 999 (ADR-0032).

From 0.4.0 seven numbers are read with the defined field after them:
the heading of HDT with `T`; the two courses of VTG with `T` and `M`
and its two speeds with `N` and `K`; the altitude and the geoidal
separation of GGA, each with `M`. The state of the number's field:

- An empty number is not available, whatever the defined field holds.
- Beside its letter, in either case, the number has the state its own
  rules give it.
- Beside another single byte it is `Invalid(Undefined(RawCode(byte)))`,
  as a paired field is for a letter outside its pair.
- Beside an empty defined field, or one of two or more bytes, it is
  `Invalid(Unparsable)`.
- The letter is judged before the number: `north,M` has the `M`.
- Each defined field qualifies the number before it and no other. A
  VTG with `T` and `M` in each other's place has two invalid courses.
- The sentence still decodes, and `RawSentence::fields` has the text.
  A sentence that ends before a defined field is a message failure,
  as before.

The two fields are not a paired field. A half-filled pair is invalid,
and here one half-filled form is ordinary traffic: a sender with no
heading writes `$IIHDT,,T`. The other is both fields empty, which the
checksum example of the standard has itself
(`$GPVTG,089.0,T,,,15.2,N,,*7F`).

The rule was checked against the logs and samples of eight public
projects, among them the regression logs of gpsd, the samples of
Signal K and a ship log of OpenRVDAS: 59,201 lines of HDT, VTG and GGA
whose checksum verifies and that have every field, with 134,925 such
pairs of fields. A letter stands beside an empty number in 23,722 of
them, and both are empty in 7,705. No pair has another letter. Text of
two or more bytes stands in the place of the letter three times and a
number has no letter once, all four in one log whose lines have a
second sentence spliced into them.

Consequences: text that was a value is an invalid field, with no
compile error. No sender is known to write it. The manual of one
survey program has an output it calls a pseudo GGA, with grid
coordinates in the place of the latitude and the longitude, and gives
the letter after its elevation as "M or F indicating meters or feet";
no such line was found in a capture. An elevation beside `F` was read
as metres before, and is now an invalid field. `marlin-nmea-0183` now
differs from gpsd and OpenCPN, which by their source read none of
these letters. The Python bindings follow with no change of their own.

## Considered options

- **Not read**, held by a test: what gpsd and OpenCPN do, by their
  source. Not chosen: the decoder then states a reference or a unit
  that the wire contradicts, and each consumer needs the check that
  the decoder left out. The case for it is that nothing in the
  captures needs the rule.
- **Fail the sentence**, as several parsers do by their source. Not
  chosen: a field's value never fails the message (ADR-0008), and the
  other numbers of a VTG are good. One parser that failed the sentence
  drew a report for the all-empty VTG of a sender with no fix, and now
  drops the one number: "values are only valid with the accompanying
  characters".
- **Read a number beside an empty defined field**, as most of the
  parsers that check the letter do, by their source. Not chosen: "a
  number is a value only beside its letter" is one rule, an altitude
  with no unit is the case where metres would be the decoder's guess,
  and no sender is known to write it.
- **An empty number beside another letter is invalid**, as a letter
  with no magnitude is in a paired field. Not chosen: there is no
  number to mislabel, and the letter with no number has to be not
  available when it is the right one.
- **Convert an altitude in feet**, as one parser does for the letter
  `f`, by its source. Not chosen: the standard defines no GGA in feet,
  and the conversion would define one from a manual.
- **Follow the letters**, so that `034.4,M,054.7,T` gives both courses.
  Not chosen: the standard defines no such VTG, and none was found.
- **Hand the letter out as a field of its own**, as TTM does for the
  reference of a bearing. Not chosen: there the letter varies. Here it
  is a constant, and a caller would have to check it beside every
  number.
- **Read a VTG with no letters**, a form that the notes of one parser
  give for old versions of the standard. Not chosen: no text of the
  standard and no capture has it. With four fields it stays a message
  failure.
