# Names and prose take the spelling of their standard

The standards these crates decode do not share a dialect. ITU-R M.1371
writes "draught" and "special manoeuvre indicator". NMEA 0183 writes
"kilometers" and "meters", and MISB ST 0601 writes "Frame Center" and
"meters". Until 0.4.0 marlin-ais had `draught_m` next to
`NavStatus::ConstrainedByDraft`, and `special_maneuver` under a doc
comment that said "manoeuvre". Prose was split close to evenly between
the two dialects, with no rule.

From 0.4.0 a name and the prose around it take the spelling of the
standard they belong to:

| Where | Standard | Dialect |
|---|---|---|
| marlin-ais | ITU-R M.1371 | British |
| marlin-nmea-envelope, marlin-nmea-0183 | NMEA 0183 | American |
| marlin-klv | MISB ST 0601 | American |
| everything else | none | British |

A module of the Python bindings follows the crate it binds, and the
Python names are the Rust names. "Everything else" is the documents,
the ADRs, the glossary, marlin-field, the fuzz crate and the rest of
the bindings: the shared modules, the tests and the guide.

Four rules settle the cases the table does not:

- A word the standard spells two ways takes the standard's dialect.
  Edition 5 of ITU-R M.1371 gives navigational status 3 as "restricted
  maneuverability" in a text that writes "manoeuvre" everywhere else,
  so the variant is `RestrictedManoeuvrability`. Edition 6 spells the
  row "restricted manoeuvrability". One word has one spelling in a
  crate.
- A term of the glossary keeps the spelling the glossary gives it.
  "Armor" is one, so `marlin_ais::armor` keeps its name in a British
  crate.
- A proper name keeps its own spelling wherever it stands: serde's
  `Serialize`, the International Maritime Organization, "Frame Center
  Latitude" quoted in a British file.
- British here is the "-ise" form. ITU-R M.1371 writes "-ize"
  ("synchronization", "organization") beside "metres" and "manoeuvre".
  marlin-ais does not follow it there: the spell checker has no dialect
  that holds the two together, and the other British files write
  "-ise".

So `DistanceUnits::Kilometers` and `ManoeuvreIndicator` stand in one
workspace, and each is the word a reader finds in the standard open
beside the code. For 0183 that standard is NMEA's own text; its IEC
edition, 61162-1, writes "kilometres". The renamed items carry a
`#[doc(alias)]` of the spelling they had, so a search of the docs for
either finds them. No
old name is kept as a deprecated alias: a field cannot have one, and
aliases for the types alone would leave the rename half done.

A spell checker holds the rule, run once for each dialect. It does not
catch "meters" in a British file, since "meter" is also a British word;
that one is a review matter.

## Considered options

- American everywhere. It renames one field, `draught_m`, and is the
  dialect of the Rust standard library's documentation and of most
  identifiers a caller meets. It gives AIS a `draft_m` that ITU, gpsd,
  pyais and libais all spell "draught".
- British everywhere. It renames `Kilometers` away from NMEA 0183's own
  word, and needs an exemption for KLV's `frame_center_*`, which is
  this ADR's rule applied to one name.
- One dialect for all prose, with only the names following their
  standard. It is simpler to hold, and it leaves a doc comment that
  spells a word differently from the name it documents, in whichever
  crates differ from the chosen dialect.
