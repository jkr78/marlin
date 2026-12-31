# Fuzz regression seeds

This directory holds a small set of inputs, found by libfuzzer or
curated by hand, that must continue to parse without panic on every
release. It is the regression corpus.

## What lives here

A handful of inputs per target. For the libfuzzer-found targets they
are the smallest minimised items in the working corpus at the time of
curation: smallest tends to correlate with "fundamental edge case",
single-byte sentence-start markers, two-byte truncations, control
characters that exercise the state machine without any payload to
distract from it. `nmea_0183_decode`, `klv_decode` and `klv_packets`
hold hand-curated inputs instead, because a blind run rarely produces a
well-formed sentence, a checksum-valid set or two keys in one buffer,
and without one the round-trip assertions and the walk past the first
packet never run. `envelope` holds four hand-curated inputs
beside its minimised ones, for the same reason: a blind run rarely
builds a sentence that parses after TAG blocks.
`ais_parser` holds four whole sentences beside its minimised ones, for
the same reason again: a blind run rarely builds a sentence whose
checksum holds over a payload of a decoded message type.
`ais_bit_reader` holds nine hand-curated inputs beside the one a run
found, for another reason: six are the reads that once panicked, a
read of 64 bits or more that starts at or past the end, and their
neighbours, and three are skips, which none of the other seeds runs.

| Target | Examples |
| --- | --- |
| `envelope` | `!` (truncated AIS start), `$` (truncated NMEA start), `$*` (start + checksum, no body), `$$` (double start), two line ends; hand-curated: a tagged sentence, two TAG blocks before a `!` sentence, a TAG block before a line end, two TAG blocks alone |
| `ais_armor` | `\0`, `\003` (control bytes through the 6-bit alphabet) |
| `ais_bit_reader` | `u(64)` and `i(64)` with 0 bits declared, `u(64)` with 8 bits declared, two `u(64)` with 2040 bits declared over 32, `u(255)` and `string(255)` with 0 bits declared, `skip(255)` with 0 bits declared, `skip(100)` then `u(64)` with 2040 bits declared over 32, `skip(3)` then `u(8)` with 16 bits declared (hand-curated: each is a first byte for `total_bits` and pairs of an operation and a width); and the input a run found for the panic, `u(65)` with 0 bits declared |
| `ais_parser` | Truncations of the full envelope→armor→decode pipeline; hand-curated: four sentences of gpsd's `test/sample.aivdm`, a Type 4, a Type 11, a Type 27 of 96 bits and a Type 27 of 168 |
| `nmea_0183_decode` | Well-formed sentences with a not-available, invalid or half-filled paired field (hand-curated, not libfuzzer-minimised) |
| `klv_decode` | Checksum-valid ST 0601 sets: every typed tag, every signed-tag sentinel, a wrong-length tag, a wrong-length occurrence beside a readable one, a tag with two readable occurrences and an unknown tag between them, tags of 128 and above up to the largest, the minimal set; and five sets `decode` refuses, there to reach those branches: two Tag 2 items, a Tag 1 with an item after it, two Tag 1 items, a tag with a leading `0x80` byte, a tag above `u32::MAX` (hand-curated, not libfuzzer-minimised; a blind run rarely produces a valid Tag 1) |
| `klv_packets` | Buffers of several packets: two back to back, a packet of another key before a UAS Datalink one, bytes before and between packets, an outer length past the buffer before a whole packet, an indefinite outer length before a whole packet, a buffer that ends partway through the key prefix, a packet `decode` refuses before one it takes, a whole packet before one cut short (hand-curated: a blind run rarely writes `06 0E 2B 34` twice) |

Filenames are SHA1 hashes of the input content, the name libfuzzer
gives a corpus entry. The hashes are stable across hosts; renaming a
libfuzzer-found seed would lose the link back to the entry that
discovered the case.

## How they get used

`just fuzz <target>` automatically copies the seeds for that target
into `fuzz/corpus/<target>/` before running. The copy is `cp -n`
(no-clobber), so a later libfuzzer run that produces a better
minimisation of an existing seed does not silently overwrite the
curated version.

After `just fuzz-clean` wipes `fuzz/corpus/`, the next `just fuzz` run
re-seeds from this directory. The regression corpus survives clean.

## Curating new seeds

When a fuzz run discovers a previously unknown panic and you fix it,
add the minimised reproducer here under the appropriate target. Keep
the SHA1 filename. The size budget for this directory is small — if
the suite grows past ~20 inputs per target, prune the oldest items
that the current code already covers via unit tests.
