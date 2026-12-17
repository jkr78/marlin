# Public structs that can grow are non-exhaustive

A public struct whose fields are all public cannot gain a field without a
breaking release: a struct literal and a pattern that names every field
both stop compiling. Until 0.4.0 that held for every struct a decoder
returns, so each further ST 0601 tag, and a second TAG block on a
sentence, was a breaking change.

From 0.4.0 a public struct is `#[non_exhaustive]` when its set of fields
follows something the crate does not control: a sentence, a message body,
the ST 0601 local set, the envelope and its TAG block, the AIVDM wrapper,
a reassembled payload, the description of a tag, a layout the caller
configures. A revision of the standard, or the crate covering more of
it, can add a field to any of these. The AIS bodies have fixed layouts,
but every one except Type 24 Part A skips spare or reserved bits that a
revision can assign, and the eight are marked as one group. The two unit
structs that are parse errors are marked too, so they can carry a cause
later, as the error enums can. A closed value type is not marked: `UtcTime`,
`UtcDate`, `Dimensions`, `Eta`, `ManufacturerId` and `RawCode` are
complete by what they are, and a caller has reason to build one or to take one apart. The
enums already followed this rule: the ones a client matches exhaustively
(`FieldState`, `Invalid`, `Kind`) are not marked.

A variant with named fields is a struct in all but name, and the same
holds for it: it cannot gain a field without a breaking release unless
the attribute stands on the variant. So each one in a public enum is
marked: `AisMessageBody::Other`, `PrdidData::Raw`,
`StaticDataB::Reserved`, and every variant of an error enum that has
named fields. None of them is sure to grow. `Other` and `Raw` hold the
whole of what was not decoded, and anything added to one could be read
from that; an error can come to report an offset or a cause it does not
report today. A unit variant and a tuple variant are not marked. A
pattern on a marked one has to be written `Variant { .. }`, which would
change every `Err(EnvelopeGroupError::LineOutOfOrder)` a caller has, and
one that needs data later gets a variant beside it, which a
non-exhaustive enum can add. The two unit structs above have no such
way out. `StaticDataB` is marked as an enum as well: part numbers 2 and
3 are reserved, and an edition that assigns one adds a variant.

The choice is not symmetric, and that decided the doubtful cases.
Removing the attribute later breaks no caller; adding it is a breaking
release. A struct or a variant marked without need costs nothing to
correct.

A marked struct has a constructor only when a public function takes it
as input: `St0601::new` for `encode`, `RawSentence::new` for the
decoders, `AivdmHeader::new` for `AisReassembler::feed_fragment`. Each takes what has no default, and the
caller assigns the other public fields. `PsxnLayout` has `Default` and
`FromStr` for the same purpose. A struct that is only returned has no
constructor: no caller builds one, a constructor would be a second place
every new field has to reach, and one can be added without a break when
a caller needs it.

`clippy::exhaustive_structs` is denied across the workspace, so a new
public struct makes the choice where it is declared: the attribute, or
an `#[allow]` that says why the type is closed. No lint reads a
variant, so a new variant with named fields is checked at review.

Consequences: outside its crate a marked struct cannot be built as a
struct literal, with or without `..base`, and a pattern on it needs `..`.
Reading a field and assigning to one are unchanged. A test in another
crate that needs a decoded body gets it by decoding bytes, and one that
compared a result with `Err(ParseUtcTimeError)` matches
`Err(ParseUtcTimeError { .. })`, since the unit value can no longer be
named there.

A marked variant behaves as a marked struct does: outside its crate it
cannot be built, and a pattern on it needs `..`, while an arm written
`Other { .. }` is unchanged. A test in another crate that compared a
result with an error it built uses `matches!` and ends the pattern in
`..`. A `SentenceSource` written outside `marlin-nmea-envelope` cannot
return `ChecksumMismatch` or `LineTooLong`. None exists, and the rule
for a constructor is the one above: it is added when a caller needs it.

## Considered options

- Private fields with accessors, the answer of the Rust API guidelines
  (C-STRUCT-PRIVATE). It gives the same protection and changes every
  field read in every caller.
- Marking only the structs with a field already planned: `St0601` for
  further tags, `RawSentence` for several TAG blocks. The next field on
  any other struct would be another breaking release.
- Marking every public struct. A caller compares a decoded time with a
  `UtcTime` it builds, and such a type cannot grow.
- `Other(UndecodedBody)`, a tuple variant around a marked struct, as the
  other bodies are. The lint would read it, it could have methods, and
  an arm written `Other { .. }` would still match. It breaks every arm
  that names a field, where the attribute breaks only those that name
  them all; it adds a public type; and the error variants need the rule
  for a variant in any case.
