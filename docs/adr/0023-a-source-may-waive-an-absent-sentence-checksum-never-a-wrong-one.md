# A source may waive an absent sentence checksum, never a wrong one

Until 0.4.0 every source required a sentence to end in `*` and two hex
digits that match the XOR of its body. NMEA 0183 4.10 (section 5.2.3)
requires that checksum in every sentence. Version 1.5 of the standard
left it optional, and some devices send none to this day: the
documentation of gpsd says that some vendors omit it. A sentence with
no checksum was `MissingChecksumDelimiter`, and a caller with such a
device had no way to read it.

From 0.4.0 a source has a checksum policy, `ChecksumPolicy`, set with
`with_checksum_policy` when the source is built:

- `Required`, the default. A sentence with no checksum is
  `MissingChecksumDelimiter`, as before.
- `Optional`. A sentence with no checksum is yielded, with
  `RawSentence::checksum_ok` `false` and a `raw` that ends at the last
  byte of its body. A sentence that has one is checked as under
  `Required`.

What is decided beside that:

- A checksum that is there and does not match is `ChecksumMismatch`
  under both values. An absent checksum says nothing about the data; a
  mismatch is evidence that the data is damaged. No typed crate reads
  `checksum_ok`, so an accepted mismatch would reach the AIS and the
  0183 decoders as a sentence like any other.
- `*00` is a checksum like any other, under both values. The card for
  this work had legacy devices sending `*00` for "checksum disabled".
  No device, manual or simulator that does so was found; no version of
  the standard that was read defines a null checksum; and `*00` is the
  correct checksum of one sentence in 256, `$IIHDT,48,T` among them.
- A `*` followed by anything but two hex digits is
  `InvalidChecksumDigits` under both values: the sender began a
  checksum and it arrived damaged. As with a TAG block, which the
  glossary calls malformed without two hex digits after its `*`, bad
  digits are a fault of form.
- A sentence with no checksum ends at a line end. In one-shot that is
  the first line end of the frame, or the end of the frame. In
  streaming it is a CR or an LF and nothing else: a `$`, a `!` or a
  backslash before any `*` is `MissingChecksumDelimiter` under both
  values, because the next sentence began before this one ended. With
  no line end yet, a streaming source waits, within its maximum line
  length (ADR-0024).
- The policy is the source's: `OneShot`, `Streaming` and `Parser` each
  take it, and it does not change after the source is built. The typed
  parsers take a source and have no setter of their own, and a decoded
  message carries no checksum status, apart from
  `Nmea0183Message::Unknown`, which hands back the `RawSentence`.
  `parse` and `parse_line` take no policy and require the checksum.
- The policy covers every sentence of the source, `!AIVDM` included,
  with no list of sentence types.
- It governs the checksum of the sentence alone. The checksum of a TAG
  block stays advisory under both values (ADR-0006).
- `checksum_ok` stays a `bool`. With two values, `false` has one
  meaning: the sentence had no checksum.
- The parsers of the Python bindings take the policy as a keyword
  argument, the typed ones too, because they build their sources
  themselves.

The practice of eleven other parsers was read from their sources, not
run, when this was decided. pynmea2 and OpenCPN accept a sentence with
no checksum, minmea does when its `strict` argument is false, and gpsd
exempts named sentence types. Eight of the eleven reject a mismatch.
kplex, a multiplexer, passes one on by default; pyais and AIS-catcher
decode one by default and flag it.

Consequences: under `Optional` a streaming source yields a sentence
with no checksum when its line end arrives, where a sentence that has
one is yielded at its second checksum digit. A sentence cut short
before its `*` is yielded: in streaming when it kept its line end, in
one-shot always. A cut after the `*` is still `InvalidChecksumDigits`.
The typed decoders refuse a sentence cut short when the cut leaves
fewer fields than the decoder requires. A cut past that count is not
seen: an RMC that lost its mode indicator reads as one sent without
it, and a field cut inside reads shortened. In a stream, a sentence
with no checksum that the next one follows with no line end between
them is not yielded: the next `$` makes it `MissingChecksumDelimiter`.
Nor is the last one of a stream that ends with no line end: a caller
that feeds datagrams to `Streaming` feeds a line end before the pull,
or `clear` discards and counts that sentence. In one-shot, a frame
with a line end before its `*` yields its first line, where `parse`
reads on to the `*`. A TAG block group gives its lines back by reading
them again from the bytes it held, and the assembler has no policy:
bytes with no `*` and no line end in them read back as a sentence with
no checksum, those of a sentence built by hand too. A device that
sends a wrong or a constant checksum is not served: a capture of one
is what would add a third value, and `ChecksumPolicy` is
`#[non_exhaustive]` for it.

## Considered options

- A second value that accepts a mismatch too, yielding the sentence
  with `checksum_ok` `false`: the design first recorded for this work,
  and a value that the unreleased main branch of pynmea2 offers.
  Turned down for the reason above, and because no device in hand
  needs it.
- `*00` read as "not verified", under `Optional` or always. The second
  would have the default policy accept a sentence whose checksum
  mismatches.
- The policy on `Parser` alone, as first recorded. `Parser` is an enum
  over the public `OneShot` and `Streaming` and has nowhere to hold
  it; made a struct, it would break those variants, and a caller that
  builds a `OneShot` would still have no choice.
- A setter on the typed parsers, or a checksum status on the decoded
  message. The source is passed in, so the caller already holds the
  one place the policy is set; a caller that must know the status of
  each sentence pulls `RawSentence` and calls `decode`, or for an AIS
  message of several fragments `parse_aivdm_wrapper` and
  `AisReassembler`.
- A list of sentence types that may come without a checksum, as gpsd
  keeps. A source reads one sender or one feed, and the caller who
  sets `Optional` knows what that sender writes.
- A status of three states in place of `checksum_ok`. None of the
  parsers read returns one, and with two values the `bool` is not
  ambiguous. `RawSentence` is `#[non_exhaustive]`, so a status can be
  added with a third value.
- A policy argument on `parse` and `parse_line`. Nothing needs it, and
  a second function can be added without a break.
- Rejecting a sentence over the checksum of its TAG block under
  `Required`, as NMEA 0183 4.10 (section 7.5) rules. ADR-0006 was
  revisited for this and stands.
