# marlin-ais reads every station against one edition

Recommendation ITU-R M.1371 is republished as numbered editions, and
stations built to several of them are on the air at once. Edition 6
(02/2026) replaced edition 5 (2014), under which marlin-ais was written.
From 0.4.0 the crate reads every message against edition 6, whatever
edition the station that sent it was built to. It has no mode per
edition and no option to read a field as an earlier edition did. One
field is read a second time as editions 2 and 3 defined it, the vendor
ID of Type 24 Part B, whose bits edition 4 gave a second meaning while
they were in use
([ADR-0025](0025-the-vendor-id-of-type-24-part-b-is-read-both-ways.md)).

A receiver cannot do otherwise for most traffic. Only Type 5 carries the
AIS version indicator, so a position report, a Class B report, an
aid-to-navigation report or a Type 24 does not say which edition its
sender follows. An edition is also written to be read this way: edition
6 takes its new fields from bits that were spare, and gives the code a
station of an earlier edition sends there, zero, the meaning that
station already had. A spare bit of Types 1 to 3 and of Type 18 became
the transmit power, with 0 as high power, the default. The two spare
bits of Type 24 Part B became the VDES capabilities, with 0 as AIS
only. The codes it assigned (EPFD 9 and 12 to 14) were unused before,
so no earlier station sends them with another meaning.

Three rules follow, for edition 6 and for the edition after it:

- One reading. A field has the meaning the newest edition the crate
  implements gives it. Where that edition took a field from spare bits,
  a station of an earlier edition reads as the default, and the doc
  comment of the field says that the value then tells nothing: `High`
  from such a station is not a statement about its power.
- A name follows a meaning, not a wording. A variant or a field is
  renamed only where the new edition gives the code a meaning the name
  no longer states. Edition 6 made code 3 of the EPFD type any combined
  GNSS, so `CombinedGpsGlonass` became `CombinedGnss`; it reworded code
  7 as "manually inputted = surveyed or charted position", which
  edition 5 already meant for an AtoN, so `Surveyed` stayed and its doc
  comment took the new words. Where an edition contradicts itself the
  name stays: edition 6 heads Type 9 as the position report of an
  aircraft station in the maritime mobile service and still lists it as
  the SAR aircraft position report in two tables, so
  `SarAircraftPositionReport` keeps its name.
- A not-available value that an edition stops stating stays not
  available. Edition 6 no longer describes IMO number 0 or the all-`@`
  vendor ID, which edition 5 gave as not available, and gives neither
  code another meaning. Every station built to an earlier edition
  sends them, so they decode as before.

The ship type was the first field read this way
([ADR-0015](0015-a-ship-type-keeps-its-category-under-a-reserved-code.md)),
and the AIS version indicator the second.

## Consequences

A code that an edition assigns turns from the invalid state into a
value, which changes behaviour without a compile error: the new variant
reaches the wildcard arm that a match on a `#[non_exhaustive]` enum
must have. Each such change is a breaking release with a section in the
migration guide.

A value can be right about the wire and say nothing about the station:
high transmit power, or AIS only, from a station built before edition 6.
A client that needs to know reads the AIS version indicator of the
station's Type 5, where it sends one.

The crate cannot be asked what edition 5 said. Its citations name the
sections and tables of edition 6, which differ from edition 5's in
every number.

## Considered options

- A table per edition, chosen by the AIS version indicator. Only Type 5
  carries it, so the choice would need the station's last Type 5, which
  a decoder of single messages does not have and which a Class B
  station or an AtoN never sends.
- A mode set by the caller, edition 5 or edition 6. It leaves the
  question to a caller who knows no more than the crate about a given
  station, and doubles every table and its tests for a reading that
  edition 6 already makes safe.
- Staying on edition 5 and adding only what a client asks for. The
  crate then calls a BeiDou receiver an undefined code and drops fields
  the recommendation in force defines, and the ship type and the
  version indicator had already moved.
