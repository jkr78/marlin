# A 0183 angle is read within the range of its quantity

Through 0.3.0 `marlin-nmea-0183` checked the range of a latitude, a
longitude, a UTC time and a date, and of no other number. A heading of
`999`, a course of `-5` and a variation of `999.9,E` were values.

NMEA 0183 version 3.01 and IEC 61162-1:2007, the editions read for
this decision, give these fields no range. HDT says "Heading, degrees
True", and HDG, RMC, VTG and TTM say as little of theirs. Both
standards do state a range where they mean one: the azimuth of GSV is
"000 to 359" and the wind angle of MWV "0 to 359 degrees". IEC adds
that a restriction on a number, a range among them, "is defined in the
sentence definition". By the letter, then, any number is a heading,
and most other parsers, by their source, read it so.

A consumer cannot use the letter. A capture of a Caterpillar MS352 has
`999.9000,E` as the variation of every RMC, which reads as a mark for
"no variation" and not as an angle. The expected output of one parser
for that capture has a variation of 999.9° and, worked out from it, a
magnetic course of 686°. A program that folds a bearing into the
circle places a radar target at 279° for a bearing of `999`. A value
is what the wire gave a meaning to (ADR-0008), and `999` has two
readings. The decoder does not pick one.

From 0.4.0:

- A heading, a course or a bearing is a value from 0 to 360, both ends
  included. Nine fields take the rule: the heading of HDT, the heading
  of HDG, the course of RMC, both courses of VTG, the bearing and the
  course of TTM, and the heading of both PRDID dialects. True, magnetic
  and relative are read alike: a relative bearing runs clockwise from
  the bow as a true one runs from north.
- A deviation or a variation is a value with a magnitude up to 180,
  so the signed number is from -180 to 180. Three paired fields take
  the rule: the deviation and the variation of HDG and the variation
  of RMC.
- A number outside the range is `Invalid(Unparsable)`, as a latitude
  beyond 90° is. The sentence still decodes, and
  `RawSentence::fields` has the text.
- 360 is a value and stays 360. The decoder does not turn it into 0.
- The rule reads the number and not the text. `-0.0` is a value, since
  it is not below 0, and `+12.5` is one.
- The pitch and the roll of PRDID and of PSXN take no bound.

The bounds are those of the quantity, as 90° is that of a latitude: a
direction is an angle of one turn, and a deviation or a variation is an
angle east or west of a reference.

360 is in the range because senders write it. A sender that rounds
359.96 to one decimal writes `360.0`; a day of VTG from one survey ship
has it in 30 lines of 86,400, beside `359.9` and `0.0`. One maker
documents the range of its headings as "[0 - 360]". Two rules of this
suite end before the same step, and each has its own reason.
`marlin-ais` reads a heading of 360 as invalid because ITU-R M.1371
says so: the field is an integer from 0 to 359. A latitude with minutes
of `60.000` is invalid because the standard fixes the form of the
field, and the carry belongs in the degrees. A heading has neither a
stated range nor a form that a carry breaks.

Consequences: text that was a value is an invalid field, with no
compile error. No sender is known to write a heading, a course or a
bearing outside the range. The documentation of that maker shows a
PRDID heading of `366.91` in an example, beside the stated range, and a
radar that gave a relative bearing from -180 to 180 would lose it; none
is known. A variation above 180 is known from two senders: the capture
above, and one line of a SeaTalk router with `244.00,E`, which was
reported as a fault. `marlin-nmea-0183` now differs from `marlin-ais`
on 360, and `marlin-klv` already decodes a platform heading of 360.
The Python bindings follow with no change of their own.

## Considered options

- **No check**, the letter of the standard and the practice of most
  parsers. Not chosen: a mark for "no data" becomes a measurement, and
  each consumer then needs the range check that the decoder left out.
- **0 up to but not including 360**, as the glossary of IEC 61162-1
  describes a heading ("usually from 000° at the reference direction
  clockwise through 359°") and as AIS defines one. Not chosen: `360.0`
  is ordinary traffic, and it has one reading.
- **Turn 360 into 0**, so that north has one spelling. Not chosen: the
  decoder hands out the number the sender wrote, and a consumer that
  wants a half-open range folds one value.
- **Fold every number into the circle**, 999 to 279 and -5 to 355. Not
  chosen: for a mark such as 999 it makes up a direction.
- **A bound of 360 for a deviation or a variation**, which the source
  of one parser has for HDG. Not chosen: `244,E` would be a second
  spelling of 116° west, and no sender is known to mean that. The one
  such line found was reported as a fault of its sender.
- **A bound for pitch and roll.** Not chosen: no source gives one. A
  consumer that reports a pitch or a roll no vessel can have is the
  reason to look again.
- **An option that reads a number outside the range.** Not chosen: no
  consumer has a sender that needs it, and the text is in
  `RawSentence::fields`.
