# A repeated single-use tag is invalid

MISB ST 0601 allows most items once in a local set. Requirement
ST 0601.13-24 (ST 0601.19, 6.1) reads: "Except for items noted with
'Multiples Allowed,' all items within an instance of a UAS Datalink LS
shall be included only once." Four items allow multiples: Tags 100, 101,
102 and 115. Every tag `marlin-klv` reads into a field of `St0601` is
single-use, the precision timestamp (Tag 2) included, and so is the
checksum (Tag 1).

The requirement binds the sender. ST 0601, ST 0107 and SMPTE ST 336 give
a receiver no rule for a set that breaks it. Through 0.3.0 `decode` took
the last readable occurrence of a scaled tag or of Tag 65 and left no
trace of the others, took the last Tag 2 while `precision_timestamp`
(`precision_timestamp_us` from 0.4.0) returned the first, and accepted a
Tag 1 anywhere, so the items after a Tag 1 in the middle of a set were
decoded without a checksum over them.

From 0.4.0 a scaled tag or Tag 65 that occurs once takes its field state
as before. One that occurs more than once is `Invalid(Unparsable)`,
whatever its occurrences hold: two readable values, a wrong length
beside a readable value, the sentinel, or the same bytes twice. Every
occurrence's bytes are kept in `unknown`, in wire order.

Tag 1 and Tag 2 fail the set instead:

- A repeated Tag 1 or Tag 2 fails the set with
  `KlvDecodeError::RepeatedTag`. The timestamp is a plain `u64` and has
  no field state to carry the fault.
- Tag 1 must be the final item (ST 0601.8-11). A set that ends with any
  other item fails with `MissingChecksum`.
- When a set has several faults the caller sees, in order: framing,
  `MissingChecksum`, `BadChecksum`, `RepeatedTag` for Tag 1,
  `RepeatedTag` for Tag 2, `BadTimestamp`. The mismatch comes before the
  repeats because one flipped bit can turn any tag byte into 1 or 2, and
  corruption should not be reported as a repeat.

ADR-0008 lists the structural reasons a decode fails. This ADR adds two
to that list for a KLV set: Tag 1 or Tag 2 repeated, and a final item
that is not Tag 1.

The reason is the suite's rule for an ambiguous wire format: the decoder
does not guess. With no receiver rule, any occurrence it picked would be
a guess, and two decoders that guess differently read two positions from
the same bytes. The invalid state already means the decoder could not
give the wire field a meaning. Failing the set for a scaled tag or
Tag 65 was not open, because a field's value never fails the set, and
one repeated tag should not cost the other fields.

`decode(encode(set)) == set` holds as before. An invalid field emits
nothing of its own and `unknown` carries every occurrence, so the set
re-encodes to a packet that repeats the tag and decodes to the same set.

Consequences: `klvdata` and `jmisb` return the last occurrence where
`marlin-klv` returns an invalid field. A client that wants one of the
values reads the occurrences from `unknown`, where a scaled tag or
Tag 65 that appears more than once is a repeat and one that appears once
had the wrong length. `unknown` is not validated on `encode`, which has
to emit a decoded set that holds a repeated tag, so a set built by hand
with a value in a field and the same tag in `unknown` encodes two items
and decodes as invalid, and a set built by hand with Tag 1 or Tag 2 in
`unknown` encodes to a packet `decode` refuses.

`precision_timestamp_us` still returns the first Tag 2 it meets and
checks nothing after it, as it checks no checksum; where `decode`
succeeds there is exactly one. The position of Tag 2 is not enforced:
the items of a set are read in any order, apart from the final Tag 1.

## Considered options

- The last occurrence wins, as `klvdata` and `jmisb` do and as `decode`
  did through 0.3.0. It gives a number in every case and hides that the
  sender broke the standard and that a second value existed.
- The first readable occurrence wins and the others are kept in
  `unknown`. It round-trips and leaves a trace, but the field still
  reads as a value the client has no reason to trust over the other.
- The last occurrence wins and the others are kept in `unknown`. It does
  not round-trip: `encode` emits the typed tags before `unknown`, so on
  the next decode a kept occurrence comes last and takes the field.
- A value when every occurrence holds the same bytes. No guess is needed
  there, but the requirement does not depend on the values, and the case
  adds a rule for an input no captured stream has shown. A capture with
  such repeats would reopen it.
- A variant of `Invalid` of its own for the repeat. It states the cause
  in the type, and it is a breaking change to `marlin-field` that the
  other two decoders can never produce. `unknown` already tells the two
  causes apart.
