# A tag is a BER-OID number read strictly into a `u32`

MISB ST 0601 encodes the tag of an item as BER-OID: "The tag is a
BER-OID encoded integer value. Single-byte tags represent tag numbers
from 1 through 127. Tag numbers greater than 127 use two-bytes (or
more)" (ST 0601.19, 7.1). SMPTE ST 336:2017, Table 5, gives that coding
to every local set whose key has `0x0B` in byte 6, as the UAS Datalink
key has. Each byte of a tag carries seven bits of the number, the most
significant group first, and the top bit is set on every byte but the
last. ST 0601.19 defines Tags 128 to 143, each two bytes on the wire:
Tag 130 is `81 02`.

Through 0.3.0 `marlin-klv` read every tag as one byte and held it as a
`u8`. A set with a tag of 128 or above was read with the second byte of
the tag as the length, so it failed with `LengthOverflow` or as an item
past the end of the packet, or it decoded to items the sender never
wrote.

From 0.4.0:

- A tag is a `u32` wherever the crate names one: `St0601::unknown`,
  `TagInfo::number`, `tag_name`, `tag_number`, and the `tag` of
  `KlvDecodeError::ItemOverrun`, `KlvDecodeError::RepeatedTag`,
  `KlvEncodeError::Unencodable` and `KlvEncodeError::OutOfRange`.
- `decode` and `precision_timestamp_us` read a tag of any number of
  bytes whose number a `u32` holds. `encode` writes a tag in the fewest
  bytes.
- A tag whose first byte is `0x80` fails the set with
  `KlvDecodeError::BadTag { offset }`, where `offset` is the first byte
  of the tag. That byte is a leading group of zeros: `80 02` is a second
  spelling of Tag 2.
- A tag above `u32::MAX` fails the set with `BadTag` too.
- A tag that the end the outer length declares cuts off is
  `KlvDecodeError::ItemOverrun { tag: None, offset }`. The `tag` of that
  variant is an `Option<u32>`.
- All three are framing faults of an item. An item is read from its
  first byte on, tag then length then value, and the first thing wrong
  with it decides, as ADR-0017 has it for the length. So a tag that is
  cut off after bytes that already put it above `u32::MAX` is `BadTag`.

ADR-0008 lists the structural reasons a decode fails, and ADR-0016 and
ADR-0017 each added two for a KLV set. This ADR adds one, `BadTag`.

The leading `0x80` is forbidden. MISB ST 0107 binds every local set to
ST 336 (requirement ST 0107.3-03), which takes the coding from ITU-T
X.690, 8.19.2: "The subidentifier shall be encoded in the fewest
possible octets, that is, the leading octet of the subidentifier shall
not have the value 80 (hexadecimal)". The requirement binds the sender,
and no standard gives a receiver a rule for a tag that breaks it. The
suite's rule for an ambiguous wire format decides: the decoder does not
guess. A decoder that reads `80 02` as Tag 2 sees a timestamp, or a
second one, where a strict decoder sees none, so the repeats and the
timestamp of ADR-0016 would depend on how lenient the reader is. Such a
set also could not re-encode to its own bytes, since `encode` writes
the fewest.

The width is the crate's own choice: ST 0601, ST 0107, ST 336 and X.690
bound neither the number nor its byte count, and ST 0107.5 names
"unlimited future growth" as the reason for the coding. A `u32` holds
every tag of four bytes and part of the five-byte range, far above any
tag a standard defines. The bound is the type and not a byte count, so
`encode` can write every tag an `St0601` can hold and `decode` reads it
back: `decode(encode(set)) == set` has no gap. A tag above the bound
fails the set, because skipping the item would lose bytes that
`unknown` is there to keep.

Consequences: `jmisb` and most other decoders read a padded tag where
`marlin-klv` fails the set. `unknown` stays unvalidated, and `encode`
writes any tag found there. The decoder counts the repeats of ADR-0016
among the tags below 256, which hold every tag it reads into a field; a
tag the crate does not type is kept once for each occurrence, whatever
its number. ST 0601.19 forbids Tag 143 at the root of a set (requirement
ST 0601.19-45); `decode` keeps it in `unknown` like any tag it does not
type. A typed field for a tag of 128 or above is an addition, since
`St0601` is `#[non_exhaustive]` (ADR-0013).

## Considered options

- A `u16`. It holds every tag a standard defines and every two-byte
  tag, and it ends partway through the three-byte range, at 65,535 of
  2,097,151. A tuple of a `u16` and a `Vec` is no smaller than one of a
  `u32`, and a wider type later is another breaking release.
- A newtype for the tag. It would hide the width for good. A caller
  that pushes `(11, bytes)` to `unknown` would have to build the type,
  and the suite holds the numbers of a standard as plain integers.
- Reading a padded tag as the number it spells, as most decoders do. It
  decodes more of what is on the wire and gives one tag two spellings.
- Skipping an item whose tag is above the bound, as MISB asks for an
  unknown item (requirement ST 0107.3-04). The set would re-encode
  without it and nothing would say so.
- A bound of four bytes on the wire. A caller could then put a tag in
  `unknown` that `encode` writes and `decode` refuses.
- A variant for each cause, a padded tag and a tag above the bound.
  `LengthOverflow` already covers every length that cannot be read, and
  a caller does the same with either: it drops the packet.
- `BadTag` for the tag that is cut off. The cause is the one of any
  other `ItemOverrun`, an outer length that disagrees with the items,
  and a caller would have to match two variants for it.
- No `tag` on `ItemOverrun`. The offset finds the item, and the tag is
  what a log line wants beside it.
