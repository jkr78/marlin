# Migrating to 0.4.0

0.4.0 changes how `marlin-ais` reports a partial the reassembler
discards. Every discard is now one record,
`AisError::ReassemblyDiscarded(DiscardedPartial)`, and
`AisError::ReassemblyTimeout` is removed (ADR-0011). The terms used below
are the "Discard", "Replacement", "Timeout" and "Eviction" entries of
[`GLOSSARY.md`](../GLOSSARY.md).

It also changes what `marlin_nmea_envelope::Streaming` does with a
sentence that never finishes; see
[`Streaming` and unfinished sentences](#streaming-and-unfinished-sentences).
`Streaming` also bounds the line where it bounded its buffer, which
removes two constructors, a constant and an error variant; see
[`Streaming` bounds the line, not the buffer](#streaming-bounds-the-line-not-the-buffer).
`OneShot` no longer lets a frame with no whole sentence cost the next
one; see
[`OneShot` and frames with no whole sentence](#oneshot-and-frames-with-no-whole-sentence).
`parse` and `OneShot` accept several TAG blocks before one sentence; see
[`parse` and TAG blocks](#parse-and-tag-blocks).
Two of the envelope changes do not compile until the caller follows
them:
[`EnvelopeError::Truncated` is removed](#envelopeerrortruncated-is-removed)
and
[`RawSentence::tag_blocks` replaces `tag_block`](#rawsentencetag_blocks-replaces-tag_block).
A third is shared with the other crates: a `RawSentence` built as a
struct literal.
An import of `SentenceSource` can become unused; see
[A `SentenceSource` import that is no longer used](#a-sentencesource-import-that-is-no-longer-used).
`AisMessage` gains the repeat indicator and becomes `#[non_exhaustive]`;
see
[`AisMessage` carries the repeat indicator](#aismessage-carries-the-repeat-indicator).
The public structs that can grow become `#[non_exhaustive]` in all four
decoder crates; see
[Structs that are `#[non_exhaustive]`](#structs-that-are-non_exhaustive).
So do the variants that have named fields, the error variants among
them; see
[Variants with named fields are `#[non_exhaustive]`](#variants-with-named-fields-are-non_exhaustive).
Numbers are named for their unit in one way across the crates, which
renames fields; see
[Numbers end in a unit token](#numbers-end-in-a-unit-token).
The PSXN angles are degrees under every layout; see
[PSXN angles are always degrees](#psxn-angles-are-always-degrees).
The floating-point fields that were `f32` are `f64`, which changes
their type and the digits a widened value showed; see
[A floating-point field is an `f64`](#a-floating-point-field-is-an-f64).
The AIS ship type is a type of its own, read against ITU-R M.1371-6, and
the codes above its table are invalid; see
[`ship_type` is a `ShipType`](#ship_type-is-a-shiptype).
Code 3 of the AIS version indicator is named for edition 6; see
[`AisVersion::Future` is `Itu1371v6`](#aisversionfuture-is-itu1371v6).
Four AIS names change their spelling to that of ITU-R M.1371; see
[AIS names are spelled as ITU-R M.1371 spells them](#ais-names-are-spelled-as-itu-r-m1371-spells-them).
marlin-ais reads every field against edition 6 of ITU-R M.1371, which
turns four EPFD codes into values and renames two; see
[EPFD codes 9 and 12 to 14 are values](#epfd-codes-9-and-12-to-14-are-values).
Navigational status 11 and 12 become values, which a wildcard arm takes
without a compile error; see
[Navigational status 11 and 12 are values](#navigational-status-11-and-12-are-values).
A Type 21 name extension can be a label, and two AtoN types are
renamed; see
[An AtoN name extension can be a label](#an-aton-name-extension-can-be-a-label).
A `match` on `AtonType` needs a wildcard arm; see
[`AtonType` is `#[non_exhaustive]`](#atontype-is-non_exhaustive).
Edition 6 turns spare bits into two fields, which marlin-ais decodes;
see
[Transmit power and VDES capabilities](#transmit-power-and-vdes-capabilities).
Type 24 Part B gains a second reading of its identification field;
see
[Type 24 Part B has a manufacturer ID](#type-24-part-b-has-a-manufacturer-id).
A KLV tag that occurs twice in one set no longer decodes to its last
value; see
[A repeated KLV tag is invalid](#a-repeated-klv-tag-is-invalid).
A KLV set that repeats Tag 1 or Tag 2, or has an item after Tag 1, no
longer decodes; see
[A KLV set ends with its one checksum](#a-klv-set-ends-with-its-one-checksum).
A KLV input with bytes after its packet, or with an item that runs past
the end of the packet, no longer decodes; see
[A KLV decode takes exactly one packet](#a-klv-decode-takes-exactly-one-packet).
A KLV tag is a `u32`, and a set with a tag of 128 or above decodes; see
[A KLV tag is a `u32`](#a-klv-tag-is-a-u32).
A sentence decoder such as `decode_gga` no longer reads a sentence of
another sentence type; see
[A sentence decoder takes its own sentence type](#a-sentence-decoder-takes-its-own-sentence-type).
A latitude or longitude that is not in the form of the standard is an
invalid field, where some such text was a value, with no compile error;
see
[A latitude or longitude is read in the form of the standard](#a-latitude-or-longitude-is-read-in-the-form-of-the-standard).
A deviation or variation whose magnitude has a sign beside its `E` or
`W` is an invalid field, where it was a value, with no compile error;
see
[The magnitude of a paired field has no sign](#the-magnitude-of-a-paired-field-has-no-sign).
A heading, a course or a bearing outside 0 to 360, or a deviation or
variation with a magnitude above 180, is an invalid field, where it was
a value, with no compile error; see
[An angle is read within the range of its quantity](#an-angle-is-read-within-the-range-of-its-quantity).
A heading of HDT, a course or a speed of VTG, or an altitude or geoid
separation of GGA that stands beside anything but its letter is an
invalid field, where it was a value, with no compile error; see
[A number is a value only beside its defined field](#a-number-is-a-value-only-beside-its-defined-field).
The UTC time of a GGA, a GLL or an RMC and the UTC date of an RMC are
renamed, which does not compile until the caller follows; see
[The UTC time of a sentence is `utc_time`](#the-utc-time-of-a-sentence-is-utc_time).
A `BitReader` string read past the end of the payload is shorter, where
it was padded with `@`, with no compile error; see
[A `BitReader` string stops at the end of the payload](#a-bitreader-string-stops-at-the-end-of-the-payload).
A Type 4 or a Type 11 has a message body, where it arrived as
`AisMessageBody::Other`, with no compile error; see
[Types 4 and 11 are decoded](#types-4-and-11-are-decoded).
So has a Type 27, at 96 bits and at 168; see
[Type 27 is decoded](#type-27-is-decoded).
The Python bindings follow each of these; see [Python](#python).
A body decoder of `marlin-ais` such as `decode_position_report_b`, which
the Python bindings do not have, no longer reads a payload of another
message type; see
[A body decoder takes its own message type](#a-body-decoder-takes-its-own-message-type).
The field of `StaticDataB::Reserved`, which the Python bindings do not
have either, is renamed; see
[`StaticDataB::Reserved` holds a part number](#staticdatabreserved-holds-a-part-number).
A numeric cast of four AIS enums gives the code of the variant, where
it gave its position, with no compile error; see
[A numeric cast of an enum that has `code()` is its code](#a-numeric-cast-of-an-enum-that-has-code-is-its-code).

```rust
#[non_exhaustive]
pub struct DiscardedPartial {
    pub cause: DiscardCause,
    pub fragments: u8,        // fragments the partial held
    pub channel: Option<u8>,  // as AivdmHeader::channel
    pub sequential_id: u8,
}

#[non_exhaustive]
pub enum DiscardCause { Replaced, TimedOut, Evicted, OutOfOrder }
```

## A match on `ReassemblyTimeout`

`ReassemblyTimeout` was queued for a timeout and for an eviction alike.
Match the record and read its cause:

```rust
// 0.3
Err(AisError::ReassemblyTimeout) => metrics.timeouts += 1,

// 0.4
Err(AisError::ReassemblyDiscarded(d)) => match d.cause {
    DiscardCause::TimedOut => metrics.timeouts += 1,
    DiscardCause::Evicted => metrics.evictions += 1,
    _ => metrics.other_discards += 1,
},
```

Both types are `#[non_exhaustive]`: the `match` needs a wildcard arm, and
the struct is read by field, never built or destructured in full.

## Two results that are new

| Input                                        | 0.3                         | 0.4                                                  |
| -------------------------------------------- | --------------------------- | ---------------------------------------------------- |
| Fragment 1 on a key with a partial open      | nothing                     | a `Replaced` record                                  |
| Fragment out of order on an open partial     | `ReassemblyOutOfOrder`      | `ReassemblyOutOfOrder`, then an `OutOfOrder` record  |
| Continuation with no partial on its key      | `ReassemblyOutOfOrder`      | unchanged                                            |
| Fragment 1 on a new key with every slot full | `ReassemblyTimeout`         | an `Evicted` record                                  |
| `tick` past the age limit                    | `ReassemblyTimeout`         | a `TimedOut` record per partial                      |

A loop that stops at the first `Err` from `next_message` now stops on a
replacement. A loop that counts errors as sentences not decoded counts
`d.fragments` for a record and one for every other error.

## Accounting for every fragment

`ReassemblyOutOfOrder` and every other `Err` from
`AisReassembler::feed_fragment` speak for the fed fragment only. A record
counts the fragments the partial held and never the fragment that caused
the discard. So, on `AisReassembler`:

fragments fed = completed + errored + discarded + held

`AisReassembler::held_fragments()` reads the last term.
`AisReassembler::in_flight()` is renamed `held_partials()`; the value is
the same.

A caller that drives `AisReassembler` directly must drain
`take_pending_error` after each `feed_fragment` and each `tick`; the queue
grows by up to one record per fragment fed until it is drained.
`AisFragmentParser::next_message` drains it for you.

## `Streaming` and unfinished sentences

`marlin_nmea_envelope::Streaming` no longer lets a sentence or its TAG
block cross a line end. A CR, LF, `$`, `!` or `\` ends an unfinished
attempt, which yields one error, and scanning resumes at that byte. The
typed parsers wrap these as `AisError::Envelope` and
`Nmea0183Error::Envelope`.

| Input                                                                              | 0.3                                             | 0.4                                                |
| ---------------------------------------------------------------------------------- | ----------------------------------------------- | -------------------------------------------------- |
| Stream starts inside a TAG block                                                   | nothing, while TAG blocks keep arriving         | `MalformedTagBlock`, then every sentence           |
| Truncated sentence, then a good one                                                | `ChecksumMismatch`; the good one is lost        | `MissingChecksumDelimiter`, then the good one      |
| Line end in place of a checksum digit                                              | `InvalidChecksumDigits`; may take the next `$`  | `InvalidChecksumDigits`; the next sentence is kept |
| Closed TAG block with no sentence directly after it, malformed or followed by junk | nothing                                         | `MalformedTagBlock`                                |

Well-formed TAG blocks that close before a line end are skipped by
`next_sentence` without an error in both versions: NMEA 0183 4.10 allows
TAG blocks with no sentence after them. It allows several TAG blocks
before one sentence too: 0.3 yielded such a sentence with the last of
them, 0.4 yields it with all of them. A malformed TAG block directly
before its sentence costs that sentence a `MalformedTagBlock` in both
versions. After a malformed TAG block that another TAG block follows,
0.4 yields the sentence with the TAG blocks that stood after the fault.

On a feed with TAG blocks, 0.3 went silent for longer than the table
says. In the first row's case, and in the second when the sentence after
the truncated one carried a TAG block, it yielded nothing more until the
feed went without a TAG block for longer than the buffer holds, and the
buffer overflowed. The same happened in the third row's case when a
single CR or LF stood in place of the first checksum digit and the next
sentence carried a TAG block.

The first sentence of a stream that starts inside a TAG block is yielded
without the TAG block that was cut. When further TAG blocks stood between
the cut one and the sentence, it is yielded with those; otherwise its
`tag_blocks` is empty. A malformed TAG block among those costs the
sentence, as it does in a stream that is whole. A caller that reads `c:`
or `g:` from the TAG block already handles a sentence without one.

A loop that counts envelope errors as a feed-quality signal sees
`MissingChecksumDelimiter` where it saw `ChecksumMismatch` for a
truncated sentence, and one error for each truncated sentence where 0.3
could fall silent after the first. Errors are new in three places: one
or more at a TAG block that is cut, at the start of a connection or
later; one for a closed TAG block with no sentence directly after it,
when it is malformed or junk follows it, which 0.3 skipped (two when it
is two backslashes with nothing between them and junk follows); and one
or more for a sentence with a reserved byte in a field, or with a `$`,
`!`, CR or LF in its TAG block's content, which 0.3 yielded. A loop that
stops at the first envelope error now stops on those.

NMEA 0183 reserves `$`, `!`, `\`, CR and LF, so a conforming sentence
holds none in a field and a conforming TAG block none in its content. A
non-conforming sentence with one of them in a field, or with a `$`, `!`,
CR or LF in its TAG block's content, is no longer yielded whole by
`Streaming`; `OneShot` and `parse` still accept it, because the frame
marks where the sentence ends. A `\` in a TAG block's content closes the
TAG block in all three.

`Streaming::clear()` is new: a caller that feeds one datagram at a time
calls it after pulling every sentence, where it had to build a new
`Streaming`. It returns the number of unconsumed bytes it dropped: a
count above zero then means the datagram ended inside a sentence or a
TAG block, or with a whole TAG block that nothing follows.

## `Streaming` bounds the line, not the buffer

`marlin_nmea_envelope::Streaming` no longer has a maximum buffer size
(ADR-0024). In 0.3 a feed that passed the maximum, 64 KiB unless set,
together with the unconsumed bytes dropped the oldest of them and
queued `EnvelopeError::BufferOverflow`. In 0.4 `feed` keeps every byte,
and the maximum is a maximum line length: a sentence or a TAG block run
that has not ended within it yields one `EnvelopeError::LineTooLong`,
and scanning resumes at the first byte past the maximum. A line is
counted from its first byte to its last, without the line end. The
default is `DEFAULT_MAX_LINE_LEN`, 4096 bytes. When the first byte past
the maximum falls inside a TAG block, what follows is read as a stream
that starts inside a TAG block is: a `MalformedTagBlock`, then the
sentence with no TAG block.

| 0.3                                  | 0.4                                                   |
| ------------------------------------ | ----------------------------------------------------- |
| `Streaming::with_capacity(n)`        | `Streaming::new().with_max_line_len(n)`               |
| `Parser::streaming_with_capacity(n)` | `Parser::from(Streaming::new().with_max_line_len(n))` |
| `DEFAULT_MAX_BUFFER_SIZE` (65536)    | `DEFAULT_MAX_LINE_LEN` (4096)                         |
| `EnvelopeError::BufferOverflow`      | `EnvelopeError::LineTooLong { max_line_len }`         |

The number means something else now: the longest line, not the bytes
held. A caller that set a buffer size to fit its reads needs no number
at all.

```rust
// 0.3: a buffer large enough for the reads
let mut source = Streaming::with_capacity(1024 * 1024);

// 0.4: no feed is too large
let mut source = Streaming::new();
```

What a caller sees at run time:

| Input                                                                  | 0.3                                             | 0.4                                        |
| ---------------------------------------------------------------------- | ----------------------------------------------- | ------------------------------------------ |
| One feed larger than the maximum, such as a file read in one call      | `BufferOverflow`, then the sentences of its end | every sentence                             |
| Feeds near half the maximum, with a pull after each                    | a `BufferOverflow` at times, with nothing lost  | every sentence, no error                   |
| A flood of bytes that begin no sentence and no TAG block, never pulled | `BufferOverflow`                                | nothing: the next pull skips them          |
| A line longer than 4096 bytes that the buffer held                     | yielded                                         | `LineTooLong`, until the maximum is raised |
| Feeds with no pull between them                                        | the maximum is held, the rest dropped           | all of it is held                          |

`BufferOverflow` said that bytes were lost. Nothing reports that in 0.4,
because no byte is lost: `LineTooLong` says that one line ran too long,
and it comes however the stream was split into feeds.

## `OneShot` and frames with no whole sentence

`marlin_nmea_envelope::OneShot` ends the frame at the pull (ADR-0012).
`next_sentence` answers for the bytes fed since its last answer and
releases them, so a frame never joins the next one. "Frame" is the entry
of that name in [`GLOSSARY.md`](../GLOSSARY.md). The typed parsers wrap
the errors as `AisError::Envelope` and `Nmea0183Error::Envelope`.

| Frame                                              | 0.3                                                                                  | 0.4                                                |
| -------------------------------------------------- | ------------------------------------------------------------------------------------ | -------------------------------------------------- |
| Truncated sentence                                 | `None`; the next frame is lost to `ChecksumMismatch`                                 | `MissingChecksumDelimiter`; the next frame is kept |
| Ends in the checksum digits                        | `None`; the next frame is lost to `InvalidChecksumDigits`                            | `InvalidChecksumDigits`; the next frame is kept    |
| Unclosed TAG block                                 | `None`, and for every later frame until one has a `\`                                | `MalformedTagBlock`; the next frame is kept        |
| Malformed TAG block and nothing else               | `None`; the next frame is lost to `MalformedTagBlock`                                | `MalformedTagBlock`; the next frame is kept        |
| A terminator alone                                 | `None`; the next frame is lost to `MissingStartDelimiter`                            | `None`; the next frame is kept                     |
| One well-formed TAG block and no sentence          | `None`; the next frame's sentence is yielded with it, or lost to `MalformedTagBlock` | `None`; the next frame is kept                     |
| Two or more well-formed TAG blocks and no sentence | `MalformedTagBlock`                                                                  | `None`                                             |

The first four rows are frames with at most one TAG block. With two or
more TAG blocks in the frame, 0.3 answered `MalformedTagBlock` at once
and kept the next frame.

A loop that feeds one frame and pulls until `None` needs no change. It
sees an error where a frame was merged into the next without one.

Code that fed one frame in two parts with a pull between them no longer
gets its sentence, or gets it without its TAG block when the pull fell
between the two: each pull answers for the part fed before it, as a
frame of its own. Feed both parts, then pull: feeds made before a pull
are joined into one frame, as before.

## `parse` and TAG blocks

`parse` answers as a `OneShot` with the default checksum policy does for
the same bytes, with one exception: for input with no sentence in it,
blank or holding only well-formed TAG blocks, `parse` returns
`MissingStartDelimiter` where `OneShot` yields `None`. `parse` returns
`MalformedTagBlock` for a TAG block with something other than a sentence
or another well-formed TAG block after it, where it returned
`MissingStartDelimiter`.

`OneShot` and `parse` now accept several TAG blocks before one sentence
and return the sentence with all of them, as `Streaming` does.
`OneShot` answered `MalformedTagBlock` for such a frame and `parse`
`MissingStartDelimiter`. A faulty sentence after several TAG blocks gets
its own error, such as `ChecksumMismatch`, where it got those.

Input that holds only well-formed TAG blocks is still
`MissingStartDelimiter` from `parse` and `None` from
`OneShot::next_sentence`. The new `parse_line` and `next_line` return
those TAG blocks; see
[`RawSentence::tag_blocks` replaces `tag_block`](#rawsentencetag_blocks-replaces-tag_block).

## `EnvelopeError::Truncated` is removed

`OneShot`, `Streaming` and `parse` never returned
`EnvelopeError::Truncated`, so a match arm that names it never ran. Code
that names the variant no longer compiles; delete the arm.

## `RawSentence::tag_blocks` replaces `tag_block`

`RawSentence::tag_block` was `Option<&[u8]>`, the content of the last
TAG block before the sentence. `RawSentence::tag_blocks` is a
`TagBlocks`: the TAG block run, every TAG block that stood directly
before the sentence, in the order sent, and empty for a sentence that
had none. The bytes `tag_block` held are the `content` of its last
`TagBlock`:

```rust
// 0.3
if let Some(bytes) = sentence.tag_block { read_c(bytes) }

// 0.4
let tag_blocks = sentence.tag_blocks;
if !tag_blocks.checksums_ok() { /* drop or count, the caller's choice */ }
let source = tag_blocks.source();      // the last s: of the run, as sent
let time = tag_blocks.unix_time();     // the last c:, seconds or milliseconds
if let Some(last) = tag_blocks.last() { read_c(last.content) }
```

A TAG block whose checksum mismatches is accepted as before (ADR-0006).
Each `TagBlock` has its own `checksum_ok`, and `checksums_ok()` says
whether all of the run matched, which is how a strict caller learns of
a mismatch. `source()`, `unix_time()` and `fields()` parse on request
and read the fields whether or not a checksum matched; a `TagBlock` has
the same three for its own fields. Code that builds a `RawSentence` by
hand reads the run from its bytes with `TagBlocks::parse`; see
[Structs that are `#[non_exhaustive]`](#structs-that-are-non_exhaustive).

`unix_time()` is `None` unless the `c:` value is whole digits. A `c:`
with a decimal fraction is read from `fields()` or from `content`. When
a run gives `s:` or `c:` more than once, in one TAG block or in several,
`source()` and `unix_time()` read the last one, as IEC 61162-450
(edition 1.1, 7.2.3.1) rules for a code that expects one value. Code
that read the first `s:` or `c:` out of the 0.3 bytes gets the last one
for such a run, and `None` from `unix_time()` when that last `c:` is not
whole digits.

A process that relays a sentence adds its own TAG block after the ones
that were there. 0.3 kept that one alone, so a caller that took a time
or a source from `c:` or `s:` got the relay's or none. In 0.4
`source()` is still the relay's, the receiver that heard the message
is `tag_blocks.first()`'s, and a `c:` that only the first TAG block
gives is what `unix_time()` returns.

TAG blocks with no sentence after them, a lone TAG block run, hold no
sentence, so `next_sentence` and `parse` yield nothing for them, as
before. `next_line` on `OneShot`, `Streaming` and `Parser`, and
`parse_line`, yield a `Line`: `Line::Sentence` with the sentence, or
`Line::TagBlocks` with a lone run. Code that is generic over the source
bounds on `LineSource` to pull them. A loop that needs the `s:` or `c:`
that a feed sends on a line of its own, or the lines of a `g:` group,
pulls lines. A source does not link them: a lone run is not attached
to the sentence after it, and a group is not assembled by it.

`TagBlockGroupAssembler`, new in 0.4, assembles the groups. Feed it
every line: it answers `Grouped::NotGrouped` for a line with no `g:`,
holds the lines of a group, and returns the group whole with its last
line, as a `TagBlockGroup` whose `source()` and `unix_time()` read
across its lines. A group it gives up comes out of `take_discard()`
with the lines it held; drain it after every `feed` and every `tick`.
Code that linked the lines by hand can read `g:` with
`TagBlocks::grouping()` or hand the lines to the assembler.

For AIS there is no loop to write. `AisFragmentParser` has a second
pull, `next_tagged_message`, that reads lines, assembles the groups and
yields each message as a `TaggedAisMessage`: the `AisMessage` and,
through `tag_blocks()`, the TAG blocks of the lines that carried it,
those of its whole group when a line is in one. Code that ran the
envelope, `parse_aivdm_wrapper`, `AisReassembler` and `decode_message`
by hand to keep the `c:` of a message can pull that instead:

```rust
// 0.3: the pipeline by hand, to keep the TAG block of the sentence
// that completed a message
while let Some(Ok(raw)) = source.next_sentence() {
    let tag_block = raw.tag_block;
    let header = parse_aivdm_wrapper(&raw)?;
    if let Some(payload) = reassembler.feed_fragment(&header)? {
        // armor::decode, decode_message, and `tag_block` beside them
    }
}

// 0.4
while let Some(result) = parser.next_tagged_message() {
    let tagged = result?;
    let time = tagged.tag_blocks().unix_time();
    let message = tagged.message;
}
```

Three things differ from that loop. The TAG blocks of every fragment
are there, not those of the last alone. A message of a group comes out
with the last line of its group. And the pull uses a group whole or
not at all: a group that does not complete yields
`AisError::GroupDiscarded` and none of its messages, where the loop
above decoded each sentence as sent. `next_message` still does that,
and still yields no TAG block.

## A `SentenceSource` import that is no longer used

`OneShot` and `Streaming` now have `feed` and `next_sentence` as
inherent methods, as `Parser` has. A call that reached the trait
methods now reaches the inherent ones, which answer the same, so a
`use` of `SentenceSource` that only served those calls on a concrete
source is now an `unused_imports` warning, and a build that denies
warnings fails on it. Remove the import:

```rust
// 0.3
use marlin_nmea_envelope::{OneShot, SentenceSource};

// 0.4
use marlin_nmea_envelope::OneShot;
```

Keep it where the code is generic over the source, with a bound on
`SentenceSource`. The trait is unchanged, and its methods answer as the
inherent ones do.

A trait of your own that gives `OneShot` or `Streaming` a method named
`feed` or `next_sentence` is now shadowed by the inherent one, and such
a call stops compiling where the signatures differ. Call your method in
path form, `YourTrait::feed(&mut source, bytes)`.

## `AisMessage` carries the repeat indicator

`AisMessage` has a new field, `repeat_indicator: u8`, the repeat
indicator of the payload (0 to 3), for every message type including
`AisMessageBody::Other`. Code that read bits 6-7 itself before calling
`decode_message` can read the field.

The struct is now `#[non_exhaustive]`. A pattern needs `..`, and a
struct literal no longer compiles outside the crate; get an `AisMessage`
from `decode_message`, `decode` or `AisFragmentParser`.

```rust
// 0.3
let AisMessage { is_own_ship, body } = message;

// 0.4
let AisMessage { is_own_ship, repeat_indicator, body, .. } = message;
```

`decode_message` needs 8 bits where it needed 6. A 6- or 7-bit payload
of a type the crate does not decode gave `AisMessageBody::Other` and now
gives `AisError::PayloadTooShort`. No AIS message is that short.

## Structs that are `#[non_exhaustive]`

The public structs that can grow with a standard or with wider coverage
are `#[non_exhaustive]`, so that a later version can add a field to one
without a breaking release (ADR-0013):

| Crate | Structs |
|---|---|
| `marlin-nmea-envelope` | `RawSentence`, `TagBlock` |
| `marlin-klv` | `St0601`, `TagInfo` |
| `marlin-ais` | `AivdmHeader`, `ReassembledPayload`, `PositionReportA`, `PositionReportB`, `ExtendedPositionReportB`, `StaticAndVoyageA`, `StaticDataB24A`, `StaticDataB24B`, `SarAircraftPositionReport`, `AidToNavigationReport` |
| `marlin-nmea-0183` | `GgaData`, `RmcData`, `VtgData`, `HdtData`, `HdgData`, `GllData`, `TtmData`, `TllData`, `PsxnData`, `PrdidPitchRollHeading`, `PrdidRollPitchHeading`, `PsxnLayout`, `ParseUtcTimeError`, `ParseUtcDateError` |

`UtcTime`, `UtcDate`, `Dimensions`, `Eta` and `RawCode` are unchanged.
`TagBlock` is new in 0.4.0 and marked from the start; `ManufacturerId`
is new and closed, as `Eta` is.

Outside the crate that defines it, such a struct no longer compiles as a
struct literal, with or without `..base`, and a pattern on it needs
`..`. Reading a field and assigning to one are unchanged.

```rust
// 0.3
let HdtData { talker, heading_true_deg } = hdt;

// 0.4
let HdtData { talker, heading_true_deg, .. } = hdt;
```

The structs a public function takes as input have a constructor. It
takes what has no default; assign the other fields.

```rust
// 0.3
let set = St0601 {
    sensor_latitude_degrees: FieldState::Value(60.1768),
    ..St0601::new(timestamp_us)
};

// 0.4
let mut set = St0601::new(timestamp_us);
set.sensor_latitude_deg = FieldState::Value(60.1768);
```

```rust
// 0.3: a sentence built from an owned copy, for a decoder
let sentence = RawSentence {
    tag_block: None,
    raw,
    start_delimiter: b'$',
    talker: Some(*b"GP"),
    sentence_type: "HDT",
    fields,
    checksum_ok: true,
};

// 0.4
let mut sentence = RawSentence::new(raw, b'$', Some(*b"GP"), "HDT", fields);
sentence.tag_blocks = TagBlocks::parse(run)?;  // if it had TAG blocks
```

```rust
// 0.3: an AivdmHeader for AisReassembler::feed_fragment
let header = AivdmHeader {
    is_own_ship: false,
    fragment_count: 2,
    fragment_number: 1,
    sequential_id: Some(3),
    channel: Some(b'A'),
    payload,
    fill_bits: 0,
};

// 0.4
let mut header = AivdmHeader::new(2, 1, payload);
header.sequential_id = Some(3);
header.channel = Some(b'A');
```

`RawSentence::new` leaves `tag_blocks` empty and `checksum_ok` at
`true`; `run` above is what `TagBlocks::as_bytes` gave for the sentence
that was copied. `AivdmHeader::new` leaves the fields as `!AIVDM,n,m,,,payload,0`
gives them, with no TAG block before it; with a fragment count above 1
it needs `sequential_id` assigned, or the reassembler answers
`AisError::MalformedWrapper`. None
of the constructors checks its arguments, as the literal did not.
`PsxnLayout` is parsed from its text form or starts from
`PsxnLayout::default()`.

The other structs are what a decoder returns and have no constructor. A
test that needs one decodes a sentence or a payload. `ParseUtcTimeError`
and `ParseUtcDateError` come from parsing a `UtcTime` or a `UtcDate`,
and the unit value can no longer be named outside the crate:

```rust
// 0.3
assert_eq!(text.parse::<UtcTime>(), Err(ParseUtcTimeError));

// 0.4
assert!(matches!(text.parse::<UtcTime>(), Err(ParseUtcTimeError { .. })));
```

## Variants with named fields are `#[non_exhaustive]`

A variant with named fields carries the attribute itself, so that a
later version can add a field to it (ADR-0013). Of the variants 0.3 had,
these are marked:

| Crate | Variants |
|---|---|
| `marlin-nmea-envelope` | `EnvelopeError::ChecksumMismatch` |
| `marlin-klv` | `KlvDecodeError::Truncated`, `KlvDecodeError::BadChecksum`, `KlvEncodeError::Unencodable`, `KlvEncodeError::OutOfRange` |
| `marlin-ais` | `AisMessageBody::Other`, `StaticDataB::Reserved` |
| `marlin-nmea-0183` | `PrdidData::Raw`, `Nmea0183DecodeError::NotEnoughFields` |

Every variant with named fields that 0.4.0 adds is marked from the
start. A unit variant and a tuple variant are unchanged, and so is an
arm that already ends in `..`, such as `AisMessageBody::Other { .. }`.

Outside the crate that defines it, a pattern that names every field of
such a variant needs `..`:

```rust
// 0.3
Err(KlvDecodeError::BadChecksum { computed, embedded }) => { /* ... */ }
AisMessageBody::Other { msg_type, raw_payload, total_bits } => { /* ... */ }

// 0.4
Err(KlvDecodeError::BadChecksum { computed, embedded, .. }) => { /* ... */ }
AisMessageBody::Other { msg_type, raw_payload, total_bits, .. } => { /* ... */ }
```

The variant can no longer be built there either. A test that compared a
result with an error it built matches the result:

```rust
// 0.3
assert_eq!(
    marlin_nmea_envelope::parse(line),
    Err(EnvelopeError::ChecksumMismatch { expected: 0x47, found: 0x46 }),
);

// 0.4
assert!(matches!(
    marlin_nmea_envelope::parse(line),
    Err(EnvelopeError::ChecksumMismatch { expected: 0x47, found: 0x46, .. }),
));
```

None of these has a constructor: each is what the crate returns. A
test that needs an `AisMessageBody::Other` decodes a payload
of a message type ITU-R M.1371 does not define, such as 0.

`StaticDataB` is `#[non_exhaustive]` as an enum too: part numbers 2 and
3 are reserved, and an edition that assigns one adds a variant. A
`match` on it outside `marlin-ais` needs a wildcard arm.

## Numbers end in a unit token

A field, getter or parameter that is a number in one fixed unit ends in
a short token for the unit (ADR-0014). The old name is gone; there is no
alias. For a field the unit is as in 0.3 and this section changes only
the name;
[A floating-point field is an `f64`](#a-floating-point-field-is-an-f64)
changes the type of some of them.

| Crate | 0.3 | 0.4 | On |
|---|---|---|---|
| `marlin-ais` | `speed_over_ground` | `speed_over_ground_kn` | `PositionReportA`, `PositionReportB`, `ExtendedPositionReportB`, `SarAircraftPositionReport` |
| `marlin-ais` | `course_over_ground` | `course_over_ground_deg` | the same four |
| `marlin-ais` | `true_heading` | `true_heading_deg` | `PositionReportA`, `PositionReportB`, `ExtendedPositionReportB` |
| `marlin-nmea-0183` | `speed_knots` | `speed_kn` | `RmcData`, `VtgData` |
| `marlin-nmea-0183` | `tcpa` | `tcpa_min` | `TtmData` |
| `marlin-klv` | the 14 fields in `_degrees`, as `sensor_latitude_degrees` | `_deg`, as `sensor_latitude_deg` | `St0601` |
| `marlin-klv` | the 5 fields in `_meters`, as `slant_range_meters` | `_m`, as `slant_range_m` | `St0601` |
| `marlin-klv` | `precision_timestamp()` | `precision_timestamp_us()` | the crate root |

```rust
// 0.3
let knots = report.speed_over_ground.value();

// 0.4
let knots = report.speed_over_ground_kn.value();
```

In KLV one value changes with the names. `TagInfo.unit` is the token
that ends the field name, where it was a word: `"deg"` for `"degrees"`,
`"m"` for `"meters"`, `"us"` for `"microseconds"`; `"mps"` is as it was.
For a tag that has a unit, `name`, an underscore and `unit` give the
name of the `St0601` field, Tag 2 included (`timestamp_us`). Code that
shows `unit` to a person, or compares it with a word, changes.

```rust
// 0.3
let field = match (tag.number, tag.unit) {
    (2, _) => "timestamp_us".to_string(), // "timestamp" + "microseconds"
    (_, Some(unit)) => format!("{}_{unit}", tag.name),
    (_, None) => tag.name.to_string(),
};

// 0.4
let field = match tag.unit {
    Some(unit) => format!("{}_{unit}", tag.name),
    None => tag.name.to_string(),
};
```

## PSXN angles are always degrees

`PsxnData::roll_deg` and `pitch_deg` could hold radians: the layout
flag `raw_radians` (the character `1` of a layout string) left every
angle unconverted. The flag is renamed `angles_in_degrees` and says
what the sensor sends in its direct roll and pitch data fields. Unset,
they are radians and the decoder converts them. Set, they are degrees
and are taken as they are. The fields hold degrees either way.

What to do depends on what the sensor sends, not on what the code set:

- The sensor sends degrees, and the flag was set so they were left
  alone. Rename the field; a layout string keeps its `1`.

  ```rust
  // 0.3
  layout.raw_radians = true;

  // 0.4
  layout.angles_in_degrees = true;
  ```

- The sensor sends radians, and the flag was set to read radians.
  Leave the flag unset, or drop the `1` from the layout string, and
  convert the degrees back with `to_radians()`. The result can differ
  from the number sent in its last bit or two. Do not keep the flag:
  the direct angles would come out as before under a name that says
  degrees, and a sine-encoded roll beside a direct pitch would decode
  to a wrong angle.

A layout with no sine-encoded data field decodes to the same numbers as
in 0.3, with or without the flag. Two cases change, both with the flag
set:

- A sine-encoded data field (`s`, `q`). The angle recovered from it was
  left in radians and is now converted: layout `q1` and a data field of
  `-0.5` give a pitch of 30, where they gave 0.5236.
- A sine-encoded roll beside a direct pitch (`ps1`). The decoder took
  the cosine of the pitch as radians. With the flag set the pitch is
  read as degrees and converted first, so the roll is right for a
  sensor that sends degrees, where 0.3 was right for one that sends
  radians.

## A floating-point field is an `f64`

A decoder holds every floating-point number as an `f64` (ADR-0027).
These were `f32`:

| Crate | Field | On |
|---|---|---|
| `marlin-ais` | `speed_over_ground_kn`, `course_over_ground_deg` | `PositionReportA`, `PositionReportB`, `ExtendedPositionReportB` |
| `marlin-ais` | `course_over_ground_deg` | `SarAircraftPositionReport` |
| `marlin-ais` | `draught_m` | `StaticAndVoyageA` |
| `marlin-ais` | `RateOfTurn::DegPerMin` | the `rate_of_turn` of `PositionReportA` |
| `marlin-nmea-0183` | `hdop`, `altitude_m`, `geoid_separation_m`, `dgps_age_s` | `GgaData` |
| `marlin-nmea-0183` | `course_true_deg`, `course_magnetic_deg`, `speed_kn`, `speed_kmh` | `VtgData` |
| `marlin-nmea-0183` | `heading_true_deg` | `HdtData` |
| `marlin-nmea-0183` | `heading_magnetic_deg`, `deviation_deg`, `variation_deg` | `HdgData` |
| `marlin-nmea-0183` | `distance`, `bearing_deg`, `speed`, `course_deg`, `cpa`, `tcpa_min` | `TtmData` |
| `marlin-nmea-0183` | `speed_kn`, `course_true_deg`, `magnetic_variation_deg` | `RmcData` |
| `marlin-nmea-0183` | `roll_deg`, `pitch_deg`, `heave_m` | `PsxnData` |
| `marlin-nmea-0183` | `pitch_deg`, `roll_deg`, `heading_deg` | `PrdidPitchRollHeading`, `PrdidRollPitchHeading` |

Code that names the type stops compiling:

```rust
// 0.3
let knots: Option<f32> = report.speed_over_ground_kn.value();

// 0.4
let knots: Option<f64> = report.speed_over_ground_kn.value();
```

The number changes with the type. An `f32` holds 12.3 kn to about seven
digits, and widening it shows what lies past them:
12.300000190734863. The field now holds the `f64` nearest the decimal
the wire carries, which equals a `12.3` in the caller's code and prints
as `12.3`. An NMEA 0183 number keeps the digits an `f32` dropped after
the seventh. A step that rounded the widened number back to its
resolution can go:

```rust
// 0.3
let knots = report
    .speed_over_ground_kn
    .value()
    .map(|v| (f64::from(v) * 10.0).round() / 10.0);

// 0.4
let knots = report.speed_over_ground_kn.value();
```

A computed number is not rounded. The rate of turn of raw code 21 is
`19.686367155032915`, where the `f32` printed `19.68637`: the two part
at the seventh digit, because the square law runs in `f64`. A PSXN
angle from radians is the same: 0.5 rad is `28.64788975654116`, where
the `f32` printed `28.647888`. A caller that shows either chooses the
digits.

A PSXN angle from a sine can part sooner, since the arcsine is steep
near ±90°: a pitch sine of -0.9999999 is 89.97438°, where it was
89.97202°. A sine within 3e-8 of ±1 was ±1 in an `f32`, so one state
changes with it. A pitch sine of -0.99999999 gave a pitch of 90° and,
by the gimbal-lock bound, an invalid roll; it gives 89.9919° and the
roll decodes.

## `ship_type` is a `ShipType`

`ship_type` on `StaticAndVoyageA`, `ExtendedPositionReportB` and
`StaticDataB24B` was `FieldState<u8>`, with every code but 0 a value. It
is `FieldState<ShipType>`, and `marlin-ais` now holds the ship type
table, Table 51 of ITU-R M.1371-6 (ADR-0015):

| Code       | 0.3            | 0.4                                 |
| ---------- | -------------- | ----------------------------------- |
| 0          | `NotAvailable` | unchanged                           |
| 1 to 99    | `Value(code)`  | `Value(ShipType)`                   |
| 100 to 255 | `Value(code)`  | `Invalid(Undefined(RawCode(code)))` |

A lookup table of your own becomes a match on the ship category:

```rust
// 0.3
let kind = match report.ship_type.value() {
    Some(70..=79) => "cargo",
    Some(80..=89) => "tanker",
    _ => "vessel",
};

// 0.4
let kind = match report.ship_type.value().map(ShipType::category) {
    Some(ShipCategory::Cargo) => "cargo",
    Some(ShipCategory::Tanker) => "tanker",
    _ => "vessel",
};
```

`ShipCategory` is `#[non_exhaustive]`, so the wildcard arm is required.
A code the table reserves keeps the ship category of its group: 87 is
still `ShipCategory::Tanker`. Two more reads give what the second digit
adds: `ShipType::hazard()` the hazard category (`X`, `Y`, `Z` or `Os`),
and `ShipType::subtype()` the ship subtype (`ShipSubtype::ContainerShip`
for 76, `ShipSubtype::IceBreaker` for 4). Each is `None` where the code
states none, and no code states both.

The table is edition 6's for every station. It assigns codes that
edition 5 reserved (38, 39 and most of 1 to 19 among them), moves no
code edition 5 assigned to another ship category, and rewords a few
rows.

`value()` no longer returns a code above 99. A caller that reports the
code whatever it is reads it from two states:

```rust
let code: Option<u8> = match report.ship_type {
    FieldState::Value(ship_type) => Some(ship_type.code()),
    FieldState::Invalid(Invalid::Undefined(RawCode(raw))) => u8::try_from(raw).ok(),
    _ => None,
};
```

## `AisVersion::Future` is `Itu1371v6`

`StaticAndVoyageA::ais_version` is the AIS version indicator of Type 5,
a 2-bit field. Edition 5 gave its code 3 as a future edition, and
ITU-R M.1371-6 Table 50 gives it as a station compliant with edition 6
or later. The variant is renamed to match, and `AisVersion::Future` is
removed:

```rust
// 0.3
matches!(report.ais_version, AisVersion::Future)

// 0.4
matches!(report.ais_version, AisVersion::Itu1371v6)
```

What decodes to the variant is unchanged: code 3, from every station,
whatever its age. The field has no further code, so a station built to
an edition after the sixth declares itself with this one.

## AIS names are spelled as ITU-R M.1371 spells them

marlin-ais had `draught_m` next to `NavStatus::ConstrainedByDraft`, and
`special_maneuver` for the field ITU-R M.1371 calls the special
manoeuvre indicator. Each crate now takes the spelling of its standard
(ADR-0020), which renames four names in marlin-ais:

| 0.3 | 0.4 |
|---|---|
| `ManeuverIndicator` | `ManoeuvreIndicator` |
| `PositionReportA::special_maneuver` | `PositionReportA::special_manoeuvre` |
| `NavStatus::RestrictedManeuverability` | `NavStatus::RestrictedManoeuvrability` |
| `NavStatus::ConstrainedByDraft` | `NavStatus::ConstrainedByDraught` |

The old names are gone; there is no deprecated alias. What decodes to
each is unchanged, and a search of the docs for the old spelling finds
the new name.

`draught_m` keeps its name. So do `DistanceUnits::Kilometers` in
marlin-nmea-0183 and the `frame_center_*` fields of marlin-klv, which
are spelled as NMEA 0183 and MISB ST 0601 spell them.

## EPFD codes 9 and 12 to 14 are values

Edition 6 of ITU-R M.1371 (02/2026) replaces edition 5, and from 0.4
marlin-ais reads every field against it, whatever edition the station
that sent the message was built to (ADR-0021). For the type of the
electronic position-fixing device that assigns four codes edition 5
left unused and widens two:

| Code | 0.3 | 0.4 |
|---|---|---|
| 3 | `EpfdType::CombinedGpsGlonass` | `EpfdType::CombinedGnss` |
| 4 | `EpfdType::LoranC` | `EpfdType::Loran` |
| 9 | `Invalid(Undefined(RawCode(9)))` | `Value(EpfdType::Bds)` |
| 10, 11 | invalid | invalid |
| 12 | `Invalid(Undefined(RawCode(12)))` | `Value(EpfdType::IntegratedPnt)` |
| 13 | `Invalid(Undefined(RawCode(13)))` | `Value(EpfdType::InertialNavigation)` |
| 14 | `Invalid(Undefined(RawCode(14)))` | `Value(EpfdType::TerrestrialRadioNavigation)` |

The two old names are gone, with no deprecated alias. `EpfdType` is
`#[non_exhaustive]`, so a match on it already has a wildcard arm, and
that arm now takes the four new variants: a station with a BeiDou
receiver, which reached the arm for the invalid state, reaches the
arm for a value. A caller that read a raw code 9, 12, 13 or 14 out of
the invalid state reads `epfd.value().map(EpfdType::code)` instead.

Code 6 is the integrated navigation system, which edition 6 abbreviates
INS, and stays `IntegratedNavigation`; the inertial navigation system
is the new code 13. Code 7 stays `Surveyed`; edition 6 words it
"manually inputted = surveyed or charted position".

## Navigational status 11 and 12 are values

Through 0.3 the navigational status codes 9 to 13 were all the invalid
state. The recommendation reserves only 9, 10 and 13. Codes 11 and 12
have a meaning, marked "regional use", in edition 5 and in edition 6:

| Code | 0.3 | 0.4 |
|---|---|---|
| 0 | `NavStatus::UnderwayUsingEngine` | `NavStatus::Underway` |
| 9, 10, 13 | invalid | invalid |
| 11 | `Invalid(Undefined(RawCode(11)))` | `Value(NavStatus::TowingAstern)` |
| 12 | `Invalid(Undefined(RawCode(12)))` | `Value(NavStatus::PushingAheadOrTowingAlongside)` |

Code 0 is renamed because edition 6 gives it as "under way" where
edition 5 gave "under way using engine". `UnderwayUsingEngine` is gone,
with no deprecated alias, so that one fails to compile.

The other two do not. `NavStatus` is `#[non_exhaustive]`, so a match on
it has a wildcard arm, and a caller that recovered the two codes from
the invalid state has arms that no longer match anything:

```rust
// 0.3: reached for a ship towing astern
FieldState::Invalid(Invalid::Undefined(RawCode(11))) => Status::TowingAstern,
// 0.4: never reached; the ship falls to the wildcard arm
_ => Status::Unknown,
```

Match the variants instead:

```rust
FieldState::Value(NavStatus::TowingAstern) => Status::TowingAstern,
FieldState::Value(NavStatus::PushingAheadOrTowingAlongside) => Status::PushingAhead,
```

Edition 5 said what codes 9 and 10 were reserved for (a future status
for high speed craft and for wing-in-ground craft). Edition 6 reserves
both for future use and says no more, so a caller that publishes them
under those names publishes a meaning the recommendation withdrew.

## An AtoN name extension can be a label

A Type 21 report has a 20-character name and an optional extension of
up to 14 characters. In edition 5 the extension only continued a name
that needed more than 20. Edition 6 gives it two more uses: a
designator added to the name ("LB1"), and, when it starts with `@@@`, a
label to show in place of the name.

`AidToNavigationReport::name` is still the name joined with its
extension, and the new `label` holds a label:

| Name field | Extension | `name` | `label` |
|---|---|---|---|
| `NORTH CARDINAL BUOY ` | `NO 7` | `NORTH CARDINAL BUOY NO 7` | not available |
| `NORTH CARDINAL` | `LB1` | `NORTH CARDINALLB1` | not available |
| `NORTH CARDINAL` | `@@@LB1` | `NORTH CARDINAL` | `LB1` |
| none | `@@@LB1` | not available | `LB1` |

Two results differ from 0.3. An extension that starts with `@@@` was
joined to the name with its `@@@`, and now leaves the name alone. A
name shorter than 20 characters is padded with `@` on the wire, and
that padding stood between the name and a plain extension
(`NORTH CARDINAL@@@@@@LB1`); it is now dropped. Nothing is put in its
place, because the recommendation says the characters are added to the
name and names no separator. A name that fills its 20 characters joins
as it did.

A display that follows edition 6 shows the label when there is one:

```rust
let shown: Option<&String> = report.label.as_ref().value().or(report.name.as_ref().value());
```

Two AtoN types are renamed, as edition 6 widens what they cover, with
no deprecated alias:

| Code | 0.3 | 0.4 |
|---|---|---|
| 2 | `AtonType::Racon` | `AtonType::RaconOrMaton` |
| 3 | `AtonType::FixedStructureOffshore` | `AtonType::FixedStructure` |

A MAtoN is a mobile AtoN, which edition 6 adds. `off_position` now has
a meaning for a fixed AtoN too: its own GNSS position is outside the
zone set at installation, which suggests a GNSS anomaly.

## `AtonType` is `#[non_exhaustive]`

A `match` on `AtonType` that names every variant no longer compiles
outside the crate. It needs a wildcard arm:

```rust
// 0.3
let shown = match report.aton_type {
    AtonType::NotSpecified => "AtoN",
    AtonType::LightVessel => "light vessel",
    // ... and the 30 other variants, each named
};

// 0.4
let shown = match report.aton_type {
    AtonType::NotSpecified => "AtoN",
    AtonType::LightVessel => "light vessel",
    // ... and the 30 other variants, each named
    _ => "AtoN of a type this match does not name",
};
```

No variant reaches the new arm in 0.4: Table 72 of ITU-R M.1371-6
names every code of the 5-bit field of Type 21, and a Type 21 report
decodes to one of the 32 variants as before. `code()`, `is_fixed()` and
`is_floating()` are unchanged.

The attribute is there for Type 28, the single-slot AtoN report that
edition 6 adds and marlin-ais does not decode. Its AtoN type is a 7-bit
field, and Table 85 continues Table 72 for it: codes 32 to 50 are
mobile AtoN types. A later version can name those codes in `AtonType`
without a breaking release.

## Transmit power and VDES capabilities

Edition 6 gives a meaning to bits that were spare, and marlin-ais
decodes them. Nothing here breaks a caller; the fields are new.

| Field | On | Wire | Values |
|---|---|---|---|
| `transmit_power` | `PositionReportA` (Types 1 to 3), `PositionReportB` (Type 18) | 1 bit | `TransmitPower::High` (0), `Low` (1) |
| `vdes_capabilities` | `StaticDataB24B` (Type 24 Part B) | 2 bits | `VdesCapabilities::AisOnly` (0), `Asm`, `AsmVdeTer`, `AsmVdeTerVdeSat` (3) |

Neither is a `FieldState`: the bits have no code for not available. A
station built to edition 5 or earlier sends zero in what were spare
bits, so it reads as `High` and as `AisOnly`. `High` from such a
station says nothing about its power, and the message does not say
which edition the station follows: only Type 5 carries the AIS version
indicator.

## Type 24 Part B has a manufacturer ID

Nothing here breaks a Rust caller; the field is new, and `vendor_id`
is unchanged.

The 42-bit field that `vendor_id` reads as seven characters is defined
two ways. Editions 2 and 3 of ITU-R M.1371 make it text. Edition 4 and
later keep the first three characters and make the rest two numbers.
`StaticDataB24B::manufacturer_id` is that second reading, a
`ManufacturerId`:

| Member | Wire | States |
|---|---|---|
| `mnemonic_code: FieldState<String>` | 18 bits, three characters | not available on all-padding |
| `unit_model_code: FieldState<u8>` | 4 bits | not available on 0, a value on 1 to 15 |
| `unit_serial_number: FieldState<u32>` | 20 bits | not available on 0 |

A Type 24 does not say which edition its station follows, and stations
of both kinds are on the air, so both readings are decoded every time
and the crate does not judge between them (ADR-0025):

| Station sends | `vendor_id` | `mnemonic_code` | `unit_model_code` | `unit_serial_number` |
|---|---|---|---|---|
| text `TRUEHDG` | `TRUEHDG` | `TRU` | 1 | 295175 |
| `SMT`, 1, 479239 | `SMTE5@G` | `SMT` | 1 | 479239 |
| `RAY` alone | `RAY` | `RAY` | not available | not available |
| nothing | not available | not available | not available | not available |

In the first row the two numbers are the bits of `EHDG`, and every
unit of that maker shows the same pair. A client that shows one
identification has to choose; a serial number that many stations share
is the sign of a station that sends text.

## A repeated KLV tag is invalid

ST 0601 lets a local set carry each scaled tag and Tag 65 once
(requirement ST 0601.13-24), and no standard says which occurrence a
receiver reads when a set breaks that. Through 0.3 `decode` took the
last readable one and dropped the others. From 0.4 it does not pick: the
field is `Invalid(Unparsable)` and every occurrence is in `unknown`, in
wire order (ADR-0016).

For a set with Tag 2, then the items below, then Tag 1, where `a` and
`b` are 4-byte values and `w` is 3 bytes:

| Items              | 0.3: field, `unknown`      | 0.4: field, `unknown`                         |
| ------------------ | -------------------------- | --------------------------------------------- |
| Tag 13 `a`         | `Value(a)`, empty          | unchanged                                     |
| Tag 13 `w`         | `Invalid(Unparsable)`, `w` | unchanged                                     |
| Tag 13 `a`, `b`    | `Value(b)`, empty          | `Invalid(Unparsable)`, `a` then `b`           |
| Tag 13 `a`, `a`    | `Value(a)`, empty          | `Invalid(Unparsable)`, `a` then `a`           |
| Tag 13 `a`, `w`    | `Value(a)`, `w`            | `Invalid(Unparsable)`, `a` then `w`           |
| Tag 13 `w`, `a`    | `Value(a)`, `w`            | `Invalid(Unparsable)`, `w` then `a`           |

Tag 65 follows the same rows. A tag the crate does not type is in
`unknown` once per occurrence, as before; that includes the four tags
ST 0601 allows more than once (100, 101, 102 and 115).

`Invalid(Unparsable)` now has two causes on a KLV field, and `unknown`
tells them apart. A caller that still wants the last occurrence reads
it there:

```rust
const SENSOR_LATITUDE: u32 = 13;

let occurrences: Vec<&[u8]> = set
    .unknown
    .iter()
    .filter(|(tag, _)| *tag == SENSOR_LATITUDE)
    .map(|(_, bytes)| bytes.as_slice())
    .collect();
match occurrences.as_slice() {
    [] => {}                      // the field holds what the wire gave
    [_wrong_length] => {}         // one occurrence, not 4 bytes
    [.., _last] => {}             // repeated: every occurrence, in wire order
}
```

The bytes are the wire count, not degrees. The crate has no public
function that scales one count, so a caller that wants the number builds
a set from the items it accepts and decodes that.

A set that `decode` returned still re-encodes and decodes to an equal
set.

## A KLV set ends with its one checksum

Tag 1 and Tag 2 are single-use as well, and ST 0601 has Tag 1 as the
final item (ST 0601.8-11). Through 0.3 `decode` took the last Tag 1 it
met as the checksum and decoded any item after it with no checksum over
it, and it took the last Tag 2 while `precision_timestamp` returned the
first. From 0.4 such a set fails (ADR-0016). Neither tag has a field
state to carry the fault: the timestamp is a plain `u64`.

| Items                                 | 0.3                                    | 0.4                        |
| ------------------------------------- | -------------------------------------- | -------------------------- |
| Tag 2, ..., Tag 1                     | decodes                                | unchanged                  |
| Tag 2, Tag 2, ..., Tag 1              | decodes with the last Tag 2            | `RepeatedTag { tag: 2 }`   |
| Tag 2, a 7-byte Tag 2, ..., Tag 1     | `BadTimestamp`                         | `RepeatedTag { tag: 2 }`   |
| Tag 2, ..., Tag 1, Tag 5              | decodes; Tag 5 is outside the checksum | `MissingChecksum`          |
| Tag 2, Tag 1, ..., Tag 1              | decodes on the final Tag 1             | `RepeatedTag { tag: 1 }`   |
| Tag 2, a 1-byte Tag 1, ..., Tag 1     | `MissingChecksum`                      | `RepeatedTag { tag: 1 }`   |
| ..., Tag 1, with no Tag 2             | `BadTimestamp`                         | unchanged                  |

Where a row ends with Tag 1, that Tag 1 verifies. The checksum is the
one in the final item and covers every byte before its value, an earlier
Tag 1 included. When it mismatches the result is `BadChecksum`, whatever is
repeated: one flipped bit can turn a tag into 1 or 2, and that is
corruption, not a repeat. A set with several faults reports the first
of framing, `MissingChecksum`, `BadChecksum`, `RepeatedTag` for Tag 1,
`RepeatedTag` for Tag 2, `BadTimestamp`.

`KlvDecodeError` is `#[non_exhaustive]`, so a `match` on it already has
a wildcard arm and compiles as before. `MissingChecksum` now means the
set does not end with a 2-byte Tag 1, and its message reads "Tag 1
checksum absent, not the final item, or not 2 bytes".

`precision_timestamp_us` is unchanged. It returns the first Tag 2 and
reads nothing after it, so it still answers for a set with a second
Tag 2 that `decode` refuses. Where Tag 2 sits among the items is not
checked.

`unknown` is not validated on `encode`. A set built by hand with a
2-byte Tag 1 or an 8-byte Tag 2 in `unknown` used to encode to a packet
that decoded; it now encodes to one `decode` refuses.

## A KLV decode takes exactly one packet

A packet is the 16-byte key, the outer length, and the items that
length covers; the items of a set total its outer length (SMPTE ST 336,
7.4). Through 0.3 `decode` checked only that the end the outer length
declares was not past the input. It read each item against the end of
the input and ignored every byte after the declared end. From 0.4 the
input to `decode` and to `precision_timestamp_us` is exactly one packet
(ADR-0017).

| Input                                                       | 0.3                               | 0.4                               |
| ----------------------------------------------------------- | --------------------------------- | --------------------------------- |
| One packet                                                  | decodes                           | unchanged                         |
| One packet, then any bytes                                  | decodes; the bytes are ignored    | `TrailingBytes { offset, count }` |
| Two packets back to back                                    | decodes to the first              | `TrailingBytes { offset, count }` |
| An item ends after the declared end, in bytes the input has | decodes when the checksum matches | `TrailingBytes { offset, count }` |
| An item ends after the declared end, where the input ends   | `Truncated`                       | `ItemOverrun { tag, offset }`     |
| The input is shorter than the outer length declares         | `Truncated`                       | unchanged                         |

`TrailingBytes.offset` is the end the outer length declares, which is
the length of the first packet, and `count` is the number of bytes after
it. `ItemOverrun.offset` is the first byte of the item, and
`ItemOverrun.tag` is an `Option`; see
[A KLV tag is a `u32`](#a-klv-tag-is-a-u32). `Truncated` now means
only that the input is shorter than the key or the outer length demands,
so it is the one framing fault that more input can cure.

A caller that holds several packets in one buffer, as a PES payload or
a file of recorded metadata may, splits the buffer with `packets` before
`decode` (ADR-0018). `packets` is new in 0.4. It reads the key and the
outer length of each packet and no item, so it yields every packet
whatever its key, and a packet that fails `decode` does not lose the
ones after it. Bytes it cannot frame as a packet are yielded as a
`KlvSplitError` that covers them, and the walk goes on after them:

```rust
use marlin_klv::{decode, packets, UAS_LS_KEY};

let mut sets = Vec::new();
for item in packets(buffer) {
    match item {
        Ok(packet) if packet.key() == &UAS_LS_KEY => {
            sets.push(decode(packet.as_bytes())?);
        }
        // A packet of another set.
        Ok(_) => {}
        // Bytes that are not a packet.
        Err(unframed) => eprintln!("{unframed}"),
    }
}
```

`encode` appends to its output, so two calls on one `Vec` leave such a
buffer, which `packets` splits back into the two.

Framing is reported in the order it is read: `BadKey`; `Truncated` or
`LengthOverflow` for the outer length; `TrailingBytes`; then
`ItemOverrun` or `LengthOverflow` for an item. So an outer length that
is too small is `TrailingBytes` whatever the checksum says, and
`ItemOverrun` is reached only when the input ends at the declared end.
`precision_timestamp_us` reports the same two faults, `ItemOverrun` for
an item up to the first Tag 2.

## A KLV tag is a `u32`

ST 0601 encodes the tag of an item as BER-OID: one byte for a tag below
128, two or more above it, seven bits of the number to a byte with the
top bit set on every byte but the last (ST 0601.19, 7.1). Tag 130 is
`81 02`. Through 0.3 `decode` read every tag as one byte, so a set with
one of Tags 128 to 143 failed or decoded to items the sender never
wrote. From 0.4 a tag is read whole and held as a `u32` (ADR-0029).

For a set with Tag 2, then the item below, then Tag 1:

| Item                                     | 0.3                               | 0.4                             |
| ---------------------------------------- | --------------------------------- | ------------------------------- |
| `70 01 AA`                               | `unknown` holds `(0x70, [AA])`    | unchanged                       |
| `81 02 01 AA`, Tag 130                   | `unknown` holds `(0x81, [01 AA])` | `unknown` holds `(130, [AA])`   |
| `81 08 01 1E`, Tag 136 of 30 s           | `Truncated`                       | `unknown` holds `(136, [1E])`   |
| `80 05 00`, a padded Tag 5               | `MissingChecksum`                 | `BadTag { offset }`             |
| `90 80 80 80 00 01 AA`, above `u32::MAX` | `LengthOverflow`                  | `BadTag { offset }`             |
| `81`, and the packet ends with no Tag 1  | `Truncated`                       | `ItemOverrun { tag: None, .. }` |

So a byte of `0x80` or above where a tag starts is no longer a tag of
that number: it is the first byte of a longer tag. 0.3 took the next
byte for the length, and the second row shows what that gave when the
lengths happened to fit: a tag and bytes the sender never wrote, with
no error. An entry of `unknown` that 0.3 returned under a tag of 128 or
above was read that way.

The type changes wherever the crate names a tag:

| Item                                      | 0.3          | 0.4                  |
| ----------------------------------------- | ------------ | -------------------- |
| `St0601::unknown`                         | `Vec<(u8, Vec<u8>)>` | `Vec<(u32, Vec<u8>)>` |
| `TagInfo::number`                         | `u8`         | `u32`                |
| `tag_name(number)`                        | takes a `u8` | takes a `u32`        |
| `tag_number(name)`                        | `Option<u8>` | `Option<u32>`        |
| `KlvDecodeError::RepeatedTag::tag`        | new in 0.4   | `u32`                |
| `KlvDecodeError::ItemOverrun::tag`        | new in 0.4   | `Option<u32>`        |
| `KlvEncodeError::Unencodable::tag`, `OutOfRange::tag` | `u8` | `u32`            |

An integer literal still compiles: `set.unknown.push((11, bytes))` needs
no change. A variable, a constant or a parameter declared `u8` is
declared `u32`, or converted with `u32::from(tag)`.

`BadTag { offset }` is a new variant of `KlvDecodeError`, with `offset`
the first byte of the tag. It has two causes. A first byte of `0x80` is
a leading group of zeros, which the coding forbids: a tag is encoded in
the fewest bytes (ITU-T X.690, 8.19.2), so `80 02` is no Tag 2. And a
number above `u32::MAX` is one the crate does not hold; no standard
defines a tag above 143. `jmisb` and most other decoders read a padded
tag as the number it spells.

`ItemOverrun.tag` is `None` when the end the outer length declares
falls inside the tag, and `Some` when it falls in the length octets or
in the value.

`BadTag` is a framing fault of an item, as `ItemOverrun` and
`LengthOverflow` are: an item is read from its first byte on, tag then
length then value, and the first thing wrong with the first such item
decides. `precision_timestamp_us` reports it for an item up to the
first Tag 2.

`encode` writes a tag from `unknown` in the fewest bytes, whatever its
number, so a set with a tag of 128 or above re-encodes and decodes to
an equal set. No field of `St0601` is typed for Tags 128 to 143 yet;
each is in `unknown` under its number.

## A sentence decoder takes its own sentence type

Each sentence type that `marlin-nmea-0183` decodes has a public sentence
decoder: `decode_gga`, `decode_hdt` and the rest. Through 0.3 a decoder
read the fields of whatever sentence it was given and failed only for
too few of them, so the caller had to check the sentence type first.
`decode_hdt` on a GGA sentence returned its UTC time as the heading:

```rust
let raw = marlin_nmea_envelope::parse(
    b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47",
)?;

// 0.3: Ok, with heading_true_deg FieldState::Value(123519.0)
// 0.4: Err(WrongSentenceType { expected: "HDT", got: "GGA".into() })
let hdt = marlin_nmea_0183::decode_hdt(&raw);
```

From 0.4 every sentence decoder compares the sentence type with its own
and returns `Nmea0183DecodeError::WrongSentenceType { expected, got }`
for another. The twelve are `decode_gga`, `decode_gll`, `decode_hdg`,
`decode_hdt`, `decode_rmc`, `decode_tll`, `decode_ttm`, `decode_vtg`,
`decode_psxn`, `decode_prdid` and the two PRDID dialect functions.
`decode_prdid` with `PrdidDialect::Unknown` never failed, and now fails
for a sentence that is not PRDID.

The comparison is the one `decode` makes to pick a decoder: the letters
of `sentence_type` as sent, with no regard to the talker or the start
delimiter. So `decode`, `decode_with` and `Nmea0183Parser` never return
the variant, and code that goes through them needs no change. Neither
does a dispatcher that matches `raw.sentence_type` and calls the decoder
of that type, as the crate's README shows.

`Nmea0183DecodeError` is `#[non_exhaustive]`, so a `match` on it has a
wildcard arm already and compiles as it is. A sentence that has too few
fields as well reports the sentence type.

A device that sends a standard layout under another address, a
proprietary one for instance, was decoded by calling the decoder of the
layout. Name the sentence type on a clone of the sentence:

```rust
// `$PXYZ,...` with the fields of a GGA
let mut restated = raw.clone();
restated.sentence_type = "GGA";
let gga = marlin_nmea_0183::decode_gga(&restated)?;
```

## A latitude or longitude is read in the form of the standard

NMEA 0183 and IEC 61162-1 give a latitude two digits of degrees and a
longitude three, then two digits of minutes, each with its leading
zeros, then an optional decimal point and a fraction of minutes of any
number of digits: `ddmm[.mm]` and `dddmm[.mm]`. The field has no sign;
the hemisphere letter beside it gives the direction. From 0.4 the
`latitude_deg` and `longitude_deg` of GGA, GLL, RMC and TLL are read in
that form only, with minutes below 60, and any other text is
`Invalid(Unparsable)`.

Through 0.3 the decoder read any numeric text, took the last two digits
before the decimal point as minutes by arithmetic, and checked only
that the result was within 90° or 180°:

| Fields | 0.3 | 0.4 |
|---|---|---|
| `0807.038,N` | `Value(8.1173)` | `Value(8.1173)` |
| `807.038,N` | `Value(8.1173)` | `Invalid(Unparsable)` |
| `04807.038,N` | `Value(48.11729999999999)` | `Invalid(Unparsable)` |
| `1131.000,E` | `Value(11.516666666666667)` | `Invalid(Unparsable)` |
| `7.5,E` | `Value(0.125)` | `Invalid(Unparsable)` |
| `+4807.038,N` | `Value(48.11729999999999)` | `Invalid(Unparsable)` |
| `4860.000,N` | `Value(49.0)` | `Invalid(Unparsable)` |
| `4875.000,N` | `Value(49.25)` | `Invalid(Unparsable)` |
| `4807,N` and `4807.,N` | `Value(48.11666666666667)` | `Value(48.11666666666667)` |

Only the fixed width tells degrees and minutes from decimal degrees. A
sender that writes `48.1173,N` may mean 48.1173°, and 0.3 read it as 48
minutes, 0.80°, in a value state. An invalid field is one the caller
can see; a position read the wrong way is not.

Nothing fails to compile. A sender that writes its degrees with no
leading zero, or that lets a rounding carry write `60.000` minutes,
gave a value and now gives an invalid field. The decoder has no option
that reads such text. A caller that has to read it takes the field
from `RawSentence::fields`.

A value can differ from 0.3 in its last place. Degrees and minutes are
each read from their own digits, where the whole text was read as one
number and split: `4807.038,N` is 48.1173, where it was
48.11729999999999.

## The magnitude of a paired field has no sign

HDG gives the magnetic deviation and the magnetic variation, and RMC
the magnetic variation, each as a paired field: a magnitude in degrees
and the letter `E` or `W`. NMEA 0183 and IEC 61162-1 give the direction
to the letter: an easterly correction is added to a magnetic reading
and a westerly one subtracted from it. The note of RMC says the same
from the side of a true course, where east subtracts. From 0.4 a
magnitude that starts with `-` or `+` is `Invalid(Unparsable)` in the
`deviation_deg` and `variation_deg` of HDG and in the
`magnetic_variation_deg` of RMC, as it is in a latitude or longitude.

Through 0.3 the decoder read the sign and then applied the letter, so
with a minus both turned the value:

| Fields | 0.3 | 0.4 |
|---|---|---|
| `3.1,E` | `Value(3.1)` | `Value(3.1)` |
| `3.1,W` | `Value(-3.1)` | `Value(-3.1)` |
| `-3.1,W` | `Value(3.1)` | `Invalid(Unparsable)` |
| `-3.1,E` | `Value(-3.1)` | `Invalid(Unparsable)` |
| `+3.1,W` | `Value(-3.1)` | `Invalid(Unparsable)` |
| `+3.1,E` | `Value(3.1)` | `Invalid(Unparsable)` |
| `-0.0,E` | `Value(-0.0)` | `Invalid(Unparsable)` |

A magnitude with a minus beside its letter has two readings. `-3.1,W`
is 3.1° west from a sender that writes the direction twice, or 3.1°
east when both are applied, and 0.3 picked the second in a value state.
The standard lets a number carry a minus and says nothing of one beside
a direction letter. A plus has one reading, which 0.3 gave. It is
invalid all the same: the standard never writes a plus, and the rule
is one rule, no sign, for every paired field.

Nothing fails to compile. One sender is known to write such a pair: the
HDG of `signalk-to-nmea0183` before its fix of 2026-04-16 has every
westerly variation with a minus and the letter `E`, in the place of the
deviation (`$IIHDG,28.65,-5.73,E,,` for 5.73° west). 0.3 read that as
-5.73, the value the sender meant, and 0.4 gives an invalid field. The
decoder has no option that reads such text. A caller that has to read
it takes the two fields from `RawSentence::fields`.

A field that is a number with no letter beside it keeps its sign:
`+12.5` is a value in a heading and `-0.5` in a pitch, as they were.
A heading of `-0.5` is invalid from 0.4 for another reason, its range:
see the next section.

## An angle is read within the range of its quantity

Through 0.3 the decoder checked the range of a latitude and a
longitude, and of no other angle. From 0.4 two more groups of fields
have a range, and a number outside it is `Invalid(Unparsable)`
(ADR-0032):

| Fields | Range |
|---|---|
| HDT `heading_true_deg`, HDG `heading_magnetic_deg`, RMC `course_true_deg`, VTG `course_true_deg` and `course_magnetic_deg`, TTM `bearing_deg` and `course_deg`, PRDID `heading_deg` | 0 to 360, both ends included |
| HDG `deviation_deg` and `variation_deg`, RMC `magnetic_variation_deg` | a magnitude up to 180, so -180 to 180 with the letter applied |

A heading, a course or a bearing:

| Text | 0.3 | 0.4 |
|---|---|---|
| `0`, `359.9` | `Value(0.0)`, `Value(359.9)` | the same |
| `360.0` | `Value(360.0)` | `Value(360.0)` |
| `360.5` | `Value(360.5)` | `Invalid(Unparsable)` |
| `999` | `Value(999.0)` | `Invalid(Unparsable)` |
| `-5` | `Value(-5.0)` | `Invalid(Unparsable)` |
| `-0.0` | `Value(-0.0)` | `Value(-0.0)` |
| `+12.5` | `Value(12.5)` | `Value(12.5)` |

A deviation or a variation:

| Fields | 0.3 | 0.4 |
|---|---|---|
| `180.0,E` | `Value(180.0)` | `Value(180.0)` |
| `180.0,W` | `Value(-180.0)` | `Value(-180.0)` |
| `180.5,E` | `Value(180.5)` | `Invalid(Unparsable)` |
| `999.5,E` | `Value(999.5)` | `Invalid(Unparsable)` |

NMEA 0183 and IEC 61162-1 give none of these fields a range. The
bounds are those of the quantity, as 90° is that of a latitude: a
direction is an angle of one turn, and a deviation or a variation is an
angle east or west of a reference. A number beyond the bound has two
readings, an angle or a mark for "no data", and 0.3 picked the angle in
a value state.

360 is a value because senders write it: one that rounds 359.96 to one
decimal has `360.0`. It stays 360, so a caller that wants a range that
ends before 360 folds that one value into 0. The rule reads the number
and not the text, so `-0.0` is a value. A TTM bearing or course has the
same range whether its reference is true or relative. The pitch and
roll of PRDID and PSXN have no range, as before.

Nothing fails to compile. No sender is known to write a heading, a
course or a bearing outside the range; the documentation of one maker
has a PRDID heading of `366.91` in an example. A variation above 180
is known from two. A capture of a Caterpillar MS352 has `999.9000,E`
in every RMC, which reads as a mark for "no variation". One line of a
SeaTalk router has `244.00,E` in an HDG, and was reported as a fault.
0.3 read these as variations of 999.9° and 244°, and 0.4 gives an
invalid field. The decoder has no option that reads such text. A
caller that has to read it takes the field from `RawSentence::fields`.

## A number is a value only beside its defined field

NMEA 0183 and IEC 61162-1 fix the content of some fields to one
letter, and call such a field a defined field: the `T` after the
heading of HDT, the `T`, `M`, `N` and `K` after the two courses and
the two speeds of VTG, and the `M` after the altitude and after the
geoid separation of GGA. Through 0.3 the decoder required these seven
fields and never read them. From 0.4 each is read with the number
before it, and the number is a value only beside its letter
(ADR-0033):

| Sentence | Number | Letter |
|---|---|---|
| HDT | `heading_true_deg` | `T` |
| VTG | `course_true_deg` | `T` |
| VTG | `course_magnetic_deg` | `M` |
| VTG | `speed_kn` | `N` |
| VTG | `speed_kmh` | `K` |
| GGA | `altitude_m` | `M` |
| GGA | `geoid_separation_m` | `M` |

The heading of an HDT, with the two fields as the sentence has them:

| Fields | 0.3 | 0.4 |
|---|---|---|
| `123.4,T` | `Value(123.4)` | `Value(123.4)` |
| `123.4,t` | `Value(123.4)` | `Value(123.4)` |
| `123.4,M` | `Value(123.4)` | `Invalid(Undefined(RawCode(77)))` |
| `123.4,` | `Value(123.4)` | `Invalid(Unparsable)` |
| `123.4,TT` | `Value(123.4)` | `Invalid(Unparsable)` |
| `north,M` | `Invalid(Unparsable)` | `Invalid(Undefined(RawCode(77)))` |
| `,T` | `NotAvailable` | `NotAvailable` |
| `,` | `NotAvailable` | `NotAvailable` |
| `,M` | `NotAvailable` | `NotAvailable` |

The other six numbers read the same way, each with its own letter. The
raw code is the byte of the letter that stands there, 77 for `M`. The
letter is judged before the number, so a number that is invalid on its
own carries the letter when the letter is wrong too.

A number beside another letter has two readings. `123.4,M` in an HDT
is a true heading with a wrong letter, or a magnetic heading in the
wrong sentence, and 0.3 picked the first in a value state. The name of
the field says the rest: 0.3 gave a GGA altitude of `545.4,F` as 545.4
in `altitude_m`. The decoder does not convert it, since the standard
defines no GGA in feet. Each letter qualifies the number before it and
no other: a VTG with `T` and `M` in each other's place has two invalid
courses, and its speeds are values.

An empty number is not available whatever stands beside it. A sender
with no heading writes `$IIHDT,,T`, and one with no fix can leave the
letters empty with the numbers (`$GPVTG,,,,,,,,,N`). Both decode as
they did.

Nothing fails to compile. No sender is known to write another letter,
or a number with no letter: 59,201 lines of HDT, VTG and GGA from
public logs and samples have neither, but for four lines of one log
whose sentences are spliced into one another. The manual of one survey
program has an output it calls a pseudo GGA, with grid coordinates in
the place of the latitude and the longitude, and gives the letter
after its elevation as "M or F"; 0.3 read an elevation beside `F` as
metres, and 0.4 gives an invalid field. The decoder has no option that
reads such text. A caller that has to read it takes the two fields
from `RawSentence::fields`.

A sentence that ends before one of these letters is `NotEnoughFields`,
as before: an HDT of one field, a VTG of fewer than eight, a GGA of
fewer than twelve. The floor of a GGA is thirteen fields, where it was
fourteen in 0.3: one that ends before the ID of the differential
reference station decodes in 0.4 with that field not available, and
one of twelve fields fails as it did (ADR-0034).

## The UTC time of a sentence is `utc_time`

Five sentences carry a UTC time, and 0.3 named it two ways: `utc` on
`GgaData`, `GllData` and `RmcData`, `utc_time` on `TtmData` and
`TllData`. All five now have `utc_time`, and the UTC date of an RMC is
`utc_date` beside it. The types, `FieldState<UtcTime>` and
`FieldState<UtcDate>`, and the values are as in 0.3. The old name is
gone; there is no alias.

| 0.3 | 0.4 | On |
|---|---|---|
| `utc` | `utc_time` | `GgaData`, `GllData`, `RmcData` |
| `date` | `utc_date` | `RmcData` |

```rust
// 0.3
let (time, date) = (rmc.utc, rmc.date);
// 0.4
let (time, date) = (rmc.utc_time, rmc.utc_date);
```

In Python the properties of `marlin.nmea.Gga`, `Gll` and `Rmc`, the
keywords of their constructors and the fields of their dataclass
mirrors, which are the keys of `dataclasses.asdict()`, take the same
names: `Gga(utc=...)` is `Gga(utc_time=...)`, and `Rmc(date=...)` is
`Rmc(utc_date=...)`. The old keyword raises `TypeError` and the old
property `AttributeError`. A `repr()` prints the new names.

## A body decoder takes its own message type

Each message type that `marlin-ais` decodes has a public body decoder:
`decode_position_report_a`, `decode_static_and_voyage_a` and the rest.
Through 0.3 a body decoder read the bits of whatever payload it was
given and failed only for too few of them, so the caller had to read the
message type first. `decode_position_report_b` on a Type 1 returned a
Type 18 made of its bits:

```rust
// `1` armors message type 1
let (bits, total_bits) = marlin_ais::armor::decode(b"13aGmP0P00PD;88MD5MTDww@2<0L", 0)?;

// 0.3: Ok, a PositionReportB read from the bits of a Type 1
// 0.4: Err(WrongMessageType { got: 1 })
let report = marlin_ais::decode_position_report_b(&bits, total_bits);
```

From 0.4 every body decoder compares the first six bits of the payload
with its own message type and returns
`AisError::WrongMessageType { got }` for another, where `got` is the
message type of the payload. The nine are `decode_position_report_a`,
which takes Types 1, 2 and 3, `decode_static_and_voyage_a`,
`decode_sar_aircraft_position_report`, `decode_position_report_b`,
`decode_extended_position_report_b`, `decode_aid_to_navigation_report`
and the three of Type 24.

Of those three, `decode_static_data_b_24a` takes part number 0 and
`decode_static_data_b_24b` part number 1. Each returns
`AisError::WrongPartNumber { got }` for a Type 24 of another part
number, the reserved 2 and 3 included. `decode_static_data_b` takes
every part number, as it did: it picks the part decoder, and returns
`StaticDataB::Reserved` for 2 and 3.

A payload with several faults reports the message type, then the part
number, then its length. One too short to hold the message type (under
6 bits) is `AisError::PayloadTooShort`, and one too short to hold the
part number (under 40) is below its floor.

`decode_message` picks the body decoder by the same six bits, so it,
`decode` and `AisFragmentParser` never return either variant, and code
that goes through them needs no change. Neither does a dispatcher that
reads the message type and calls the decoder of that type. `AisError` is
`#[non_exhaustive]`, so a `match` on it has a wildcard arm already and
compiles as it is.

## `StaticDataB::Reserved` holds a part number

`decode_static_data_b` returns `StaticDataB::Reserved` for a Type 24
whose part number is 2 or 3. The field that holds the number was
`part_code` and is `part_number`, the name ITU-R M.1371 gives it and
the one `AisError::WrongPartNumber` uses:

```rust
// 0.3
StaticDataB::Reserved { mmsi, part_code } => { /* ... */ }
// 0.4
StaticDataB::Reserved { mmsi, part_number, .. } => { /* ... */ }
```

Code that names `part_code` no longer compiles; rename it. The `..` is
there because the variant is `#[non_exhaustive]`; see
[Variants with named fields are `#[non_exhaustive]`](#variants-with-named-fields-are-non_exhaustive).
There is no
deprecated alias, and a search of the docs for `part_code` finds the
field. The value is unchanged, and an arm written
`StaticDataB::Reserved { .. }` needs no change. `decode_message` turns
the variant into `AisMessageBody::Other`, so code that goes through it
never saw the field.

## A numeric cast of an enum that has `code()` is its code

Five enums of `marlin-ais` have `code()`, which returns the code a
variant was decoded from: `NavStatus`, `EpfdType`, `ManoeuvreIndicator`,
`PositioningStatus` and `AtonType`. From 0.4 each variant of the five
has that code as its discriminant, so a numeric cast gives the code
too (ADR-0031). Through 0.3 the cast gave the position of the variant
in the enum:

| Cast to `u8` | 0.3 | 0.4 |
|---|---|---|
| `NavStatus::Underway` to `UnderwaySailing` | 0 to 8 | 0 to 8 |
| `NavStatus::AisSartActive` | 9 | 14 |
| `EpfdType::Gps` to `Galileo` | 0 to 7 | 1 to 8 |
| `EpfdType::InternalGnss` | 8 | 15 |
| `ManoeuvreIndicator::NoSpecial`, `Special` | 0, 1 | 1, 2 |
| `PositioningStatus::ManualInput`, `DeadReckoning`, `Inoperative` | 0, 1, 2 | 61, 62, 63 |
| any `AtonType` | 0 to 31 | 0 to 31 |

The rows use the 0.4 names. Nothing here fails to compile: code that
casts one of these compiles as before and gets the number in the right
column. `code()` returns what it did, so code that calls it needs no
change. A caller that stored or sent the 0.3 number of a cast, or
compares a cast with a literal, changes the literal or converts what
it stored. The compiler points at none of these: search for a cast
(`as u8`, `as i32` and the like) of a value of the first four enums.

In Python the integer of a member was the code already:
`int(NavStatus.AIS_SART_ACTIVE)` is 14 in 0.3 and in 0.4.

## A `BitReader` string stops at the end of the payload

`BitReader::string(chars)` returns a character for each 6-bit group
that starts before the end of the payload. Through 0.3 it returned
`chars` characters and read each group past the end as zeros, which
decode to `@`:

```rust
// 12 bits that hold "AB"
let mut r = BitReader::new(&[0x04, 0x20], 12);
// 0.3: "AB@@". 0.4: "AB".
let s = r.string(4);
```

Nothing here fails to compile. Code that trims the `@` from the
result, as the decoders of `marlin-ais` do, needs no change. Code that
relies on the length, to slice a fixed column or to compare with a
padded literal, pads the result:

```rust
let s = format!("{:@<4}", r.string(4)); // "AB@@"
```

The cursor advances by `chars` × 6 bits as before, and `u`, `i` and
`b` still read zeros past the end (ADR-0007). A string has no fixed
size, so with the zeros the count decided how much memory a read took:
`string(usize::MAX)` panicked, and a smaller count that no allocation
could meet aborted the process. The end is `total_bits` or the end of
the buffer, whichever comes first.

## Types 4 and 11 are decoded

A Type 4, the base station report, and a Type 11, the UTC and date
response of a mobile station, decode to
`AisMessageBody::Type4(BaseStationReport)` and
`AisMessageBody::Type11(BaseStationReport)`. Through 0.3 both arrived as
`AisMessageBody::Other`.

Nothing here fails to compile: `AisMessageBody` is `#[non_exhaustive]`,
so a `match` on it has a wildcard arm, and the two message types now
reach that arm. Code that read them out of `Other` no longer sees them
there:

```rust
match &message.body {
    // 0.3: a Type 4 came here. 0.4: it does not.
    AisMessageBody::Other { msg_type: 4, raw_payload, total_bits, .. } => {
        let mut r = BitReader::new(raw_payload, *total_bits);
        // ...
    }
    // 0.4: a Type 4 comes here.
    AisMessageBody::Type4(report) => {
        let year = report.utc_date_time.year;
        // ...
    }
    _ => {}
}
```

A payload of either message type that is shorter than 168 bits is now
`AisError::PayloadBelowFloor`, where it was an `Other` of that length.

In Python the two have the type tags `"type4"` and `"type11"` and the
body class `marlin.ais.BaseStationReport`, where they had `"other"` and
`Other`. A chain over the type tags or the body classes that ends with a
branch for one it does not name takes them there. A payload shorter
than 168 bits raises `PayloadBelowFloorError`, an `AisError`, from
`next_message()` and from strict iteration, and lenient iteration skips
it.

## Type 27 is decoded

A Type 27, the AIS satellite message, decodes to
`AisMessageBody::Type27(SatelliteMessage)`. Through 0.3 it arrived as
`AisMessageBody::Other`. Before edition 6 of ITU-R M.1371 the standard
named it the long-range broadcast message.

Nothing here fails to compile: a `match` on `AisMessageBody` has a
wildcard arm, and the message type now reaches that arm. Code that read
it out of `Other` no longer sees it there:

```rust
match &message.body {
    // 0.3: a Type 27 came here. 0.4: it does not.
    AisMessageBody::Other { msg_type: 27, raw_payload, total_bits, .. } => {
        let mut r = BitReader::new(raw_payload, *total_bits);
        // ...
    }
    // 0.4: a Type 27 comes here.
    AisMessageBody::Type27(message) => {
        let course = message.course_over_ground_deg;
        // ...
    }
    _ => {}
}
```

The speed and the course are whole numbers, a `FieldState<u8>` and a
`FieldState<u16>`, where a Class A position report has an `f64` under
the same field names. Code that reads `course_over_ground_deg` of every
position report converts this one.

Receivers hand a Type 27 over at 96 bits and at 168. Both decode to the
same body, and the body does not say how long the payload was, which
`total_bits` of `Other` did. A payload shorter than 96 bits is now
`AisError::PayloadBelowFloor`, where it was an `Other` of that length.

In Python the message has the type tag `"type27"` and the body class
`marlin.ais.SatelliteMessage`, where it had `"other"` and `Other`. A
chain over the type tags or the body classes that ends with a branch
for one it does not name takes it there. A payload shorter than 96 bits
raises `PayloadBelowFloorError`, an `AisError`, from `next_message()`
and from strict iteration, and lenient iteration skips it.

## A payload below its floor names its message type

Through 0.3 a payload below the floor of its message type was
`AisError::PayloadTooShort`, a unit variant whose message was the same
for every message type and length. A caller that counted such failures
by message type read the payload again.

From 0.4 it is `AisError::PayloadBelowFloor`:

```rust
// 0.3
Err(AisError::PayloadTooShort) => metrics.short += 1,

// 0.4
Err(AisError::PayloadBelowFloor { msg_type, floor_bits, total_bits, .. }) => {
    metrics.short[usize::from(msg_type)] += 1;
}
Err(AisError::PayloadTooShort) => metrics.no_message_type += 1,
```

`msg_type` is the message type of the payload: `decode_position_report_a`
names the one of Types 1, 2 and 3 that was sent. `floor_bits` is the
floor of the body decoder and `total_bits` the number of bits in the
payload.

An arm on `PayloadTooShort` still compiles and no longer sees these
payloads. The variant is left for a payload too short to hold the
message type and the repeat indicator, which has no message type to
name: under 6 bits at a body decoder, under 8 at `decode_message`, and
an empty payload that declares fill bits at `armor::decode`. Its
message is "payload too short to hold the message type and repeat
indicator".

`decode_static_data_b_24a` and `decode_static_data_b_24b` return
`PayloadBelowFloor` for a payload too short to hold the part number,
under 40 bits, with the floor of the decoder called: 160 or 168.

`AisError` is 24 bytes on a 64-bit target, where it was 3.

In Python such a payload raises `marlin.ais.PayloadBelowFloorError`, a
subclass of `AisError`, with the attributes `msg_type`, `floor_bits`
and `total_bits`. `except AisError` catches it as before. Code that
matched "payload too short" in the message catches the class instead.

## Python

A discarded partial raises `marlin.ais.PartialDiscardedError`, a
subclass of `ReassemblyError`, once per partial. Its `partial` is the
discard record, a `marlin.ais.DiscardedPartial` with the cause, the
fragment count, the channel and the sequential id; the message names
the cause and the count too. A replaced partial raises where it was
silent, so `iter(strict=True)` stops on it, and a fragment out of order
on an open partial raises twice, once as each class.

`StreamingParser` and `Nmea0183Parser.streaming()` raise `EnvelopeError`
for each unfinished sentence described above, and `AisParser.streaming()`
raises `AisError` with it as the cause. So `iter(strict=True)` now stops
at a TAG block that is cut, at the start of a connection or later; on a
closed TAG block with no sentence directly after it, when it is
malformed or junk follows it, which 0.3 skipped; and on a sentence with
a reserved byte in a field, or with a `$`, `!`, CR or LF in its TAG
block's content, which 0.3 yielded.

`StreamingParser`, `AisParser.streaming()` and
`Nmea0183Parser.streaming()` take `max_line_len` where they took
`max_size`: the maximum line length in bytes, 4096 unless given, as in
[`Streaming` bounds the line, not the buffer](#streaming-bounds-the-line-not-the-buffer).
It is keyword-only, so a positional `max_size` raises `TypeError`, as
the keyword `max_size` does. `EnvelopeError.variant` is
`"line_too_long"` for a line past the maximum, and `"buffer_overflow"`
is gone. `feed` keeps every byte:

```python
# 0.3 yielded the sentences of the last 64 KiB; 0.4 yields them all
parser = StreamingParser()
parser.feed(path.read_bytes())
for sentence in parser:
    ...
```

`OneShotParser.next_sentence()` raises `EnvelopeError` for a frame with
a truncated sentence and at most one TAG block, where it returned
`None`, and the frame after it is parsed on its own. `iter(strict=True)`
on a one-shot parser stops on such a frame. The one-shot
`Nmea0183Parser` and `AisParser` change the same way; `AisParser` raises
`AisError` with the `EnvelopeError` as its cause. `parse()` raises
`"malformed_tag_block"` for a TAG block with something other than a
sentence or another well-formed TAG block after it.

`RawSentence.tag_blocks`, a `TagBlocks`, replaces `RawSentence.tag_block`,
which was `bytes | None`. It holds a `TagBlock` for each TAG block that
stood directly before the sentence, in the order sent, with `len()`, an
integer index and iteration, and is empty for a sentence that had none:

```python
# 0.3
if sentence.tag_block is not None:
    read_c(sentence.tag_block)

# 0.4
tag_blocks = sentence.tag_blocks
if not tag_blocks.checksums_ok: ...   # drop or count, the caller's choice
source = tag_blocks.source            # the last s: of the run, as sent
time = tag_blocks.unix_time           # the last c:, seconds or milliseconds
if tag_blocks:
    read_c(tag_blocks[-1].content)
```

`as_dict()` has `"tag_blocks"`, a list of one dict for each TAG block,
where it had `"tag_block"`, and the dataclass mirror has `tag_blocks`, a
tuple of `marlin.dataclasses.TagBlock`: a consumer that compares whole
dicts sees the change, and code that builds
`marlin.dataclasses.RawSentence` itself passes the tuple.
`next_line()`, `lines()` and `parse_line()` are new, and yield a
`TagBlocks` for TAG blocks that have no sentence after them; iterating a
parser still yields sentences only.
`StreamingParser.clear()` is new, and returns the same count.

`AisMessage.repeat_indicator` is new. The constructor takes it as an
optional fourth argument, so existing calls work. `repr()` shows it, and
the dataclass mirror has the field, so a consumer that compares whole
dicts sees one more key. A 6- or 7-bit payload of a type with no
binding class raises `AisError`, where it gave an `Other`.

Every name in the table of
[Numbers end in a unit token](#numbers-end-in-a-unit-token) changes the
same way in Python: the property, the constructor keyword where the
class takes the field in its constructor, and the field of the
dataclass mirror where the class has one, and with the mirror the key
of `dataclasses.asdict()`.
`marlin.klv.precision_timestamp_us` and the `unit` of a
`marlin.klv.TagInfo` change as in Rust.
`repr()` of a `TagInfo` shows the new unit. A dataclass mirror's
`repr()` is the generated one: it prints the field names and follows
them.

`repr()` of a message class prints every property, each under the
property's own name and as Python prints its value. It printed a few of
them, some under a name no property has:

```text
0.3  Hdg(talker=b"HC", heading_magnetic=FieldState.Value(98.5), deviation=FieldState.NotAvailable(), variation=FieldState.Value(-12.5))
0.4  Hdg(talker=b'HC', heading_magnetic_deg=FieldState.Value(98.5), deviation_deg=FieldState.NotAvailable(), variation_deg=FieldState.Value(-12.5))
```

That holds for the AIS message classes with `Other` and `AisMessage`,
the NMEA 0183 message classes with `Unknown`, `Psxn` and `Prdid`, and
`marlin.klv.St0601`, whose `repr()` now has all 23 properties.
`UtcTime` and `UtcDate` print `UtcTime(hour=9, minute=27, second=50,
millisecond=123)` and `UtcDate(day=1, month=2, year_yy=26)`. Code that
compares or parses the text of a `repr()` reads the properties instead,
or compares the objects themselves or their dataclass mirrors: the text
is for a person to read and may change in any release. A
`marlin.envelope.RawSentence` still prints a summary, with each value
as Python prints it and its fields counted:
`RawSentence(talker=b'GP', sentence_type='GGA', 14 fields,
checksum_ok=True)`, where it printed `talker=b"GP"`, `fields=14` and
`checksum_ok=true`. A `PsxnLayout` prints `PsxnLayout('rph')`, where it
printed `PsxnLayout("rph")`, alone and in the `repr()` of a
`DecodeOptions`.

A binding class compares and hashes by what it holds (ADR-0026), where
the class of a message compared by identity:

```python
# 0.3: False, two objects. 0.4: True, every property is equal.
Gga(talker=b"GP", latitude_deg=60.5) == Gga(talker=b"GP", latitude_deg=60.5)
```

That holds for the AIS message classes with `Other`, `AisMessage` and
`TaggedAisMessage`, the NMEA 0183 message classes with `Psxn`, `Prdid`
and its three bodies, `PsxnLayout`, `DecodeOptions` and
`marlin.klv.St0601`. The value types, the enums and the classes of
`marlin.envelope` compared this way already. Three things to look for:

- Code that used `==`, `in` or `list.index` to find one object among
  messages now finds the first equal one. Use `is` where the object
  itself is meant.
- A `set` or a `dict` keyed by messages holds equal messages once. Key
  by `id(message)` to keep every object.
- `St0601` has setters, so it has no hash: `hash(local_set)`, a
  `St0601` in a `set` and one as a `dict` key raise `TypeError`. Key by
  `id(local_set)`, or by `timestamp_us` where that names the set.

A binding object is never equal to its dataclass mirror; convert with
`to_dataclass` and compare two of a kind. `AisMessage` compares its
`type_tag` with the rest, so a Type 1 and a Type 2 over equal bodies
are unequal, and a `TaggedAisMessage` compares its TAG blocks, so one
report heard through two receivers is two unequal objects whose
`message` is equal. A float compares as Python compares it: `0.0`
equals `-0.0`, and an object that holds a NaN is unequal to itself and
is not found again in a `set` or a `dict`. No decoder yields a NaN.

A float property reads the double the decoder holds, as in
[A floating-point field is an `f64`](#a-floating-point-field-is-an-f64),
where it read a 32-bit float widened to a double:

```python
# 0.3: 12.300000190734863, and False. 0.4: 12.3, and True.
report.speed_over_ground_kn.value
report.speed_over_ground_kn == FieldState.Value(12.3)
```

That holds for every float property of `marlin.nmea` that is not a
latitude or a longitude, for `speed_over_ground_kn`,
`course_over_ground_deg` and `draught_m` of `marlin.ais`, and for
`RateOfTurn.DegPerMin.deg_per_min`.
`repr()` and JSON written from `dataclasses.asdict()` lose the same
digits, so a stored copy of either differs from a new one. A comparison
with a tolerance passes as before. A constructor keeps the double it is
given, where it narrowed it to 32 bits. So two messages built from
doubles that differ past the seventh digit are unequal, where they were
equal, and a value above 3.4e38 is kept, where it was stored as `inf`.

`Psxn.roll_deg` and `pitch_deg` change with the Rust fields, in both
cases above: with the character `1` in the string of a `PsxnLayout`, an
angle recovered from an `s` or a `q` is degrees where it was radians,
and a roll from an `s` beside a direct pitch is a different angle. The
bindings do not expose the flag by name; for a sensor that sends
radians, drop the `1` and convert with `math.radians()`.

`marlin.nmea.PsxnSlot` is removed, in the bindings only: the Rust enum
stays. No function took one or returned one, so no call changes. An
import of the name raises `ImportError` and `marlin.nmea.PsxnSlot`
raises `AttributeError`: delete the import and any use of its members.
A `PsxnLayout` is built with `PsxnLayout.from_str`, as before.

`ship_type` on `StaticAndVoyageA`, `ExtendedPositionReportB` and
`StaticDataB24B` is `FieldState[ShipType]`, with the same three rows as
the Rust table above: a code from 100 to 255 is
`FieldState.Invalid(code)`. `marlin.ais.ShipType` has `code`, `category`
(a `ShipCategory`), `hazard` (a `HazardCategory` or `None`) and
`subtype` (a `ShipSubtype` or `None`), and `int(ship_type)` is the code.
A constructor takes a `ShipType` where it took an `int`:
`ship_type=ShipType(70)`, and `ShipType(code)` raises `ValueError` for a
code that is not from 1 to 99. The dataclass mirrors keep the code as
an `int`, so `dataclasses.asdict()` gives the same value for a code
from 0 to 99, and the invalid state with the code for one above:
`{"kind": "invalid", "code": 100}` for 100.

`marlin.ais.AisVersion.ITU1371V6` replaces `AisVersion.FUTURE`, as
`Itu1371v6` replaces `Future` in Rust; its int is still 3.
`StaticAndVoyageA()` now defaults `ais_version` to
`AisVersion.ITU1371V1`, the wire code 0, where it defaulted to code 3.
Code that builds a `StaticAndVoyageA` without the keyword and reads the
version back, or compares its dataclass mirror, sees 0 where it saw 3;
pass `ais_version=AisVersion.ITU1371V6` to keep the old code.

`marlin.ais` reads edition 6 of ITU-R M.1371 as the Rust crate does,
with the same results; the four sections from
[EPFD codes 9 and 12 to 14 are values](#epfd-codes-9-and-12-to-14-are-values)
on give the tables. The member names are the Rust names in upper case:
`EpfdType.BDS`, `INTEGRATED_PNT`, `INERTIAL_NAVIGATION`,
`TERRESTRIAL_RADIO_NAVIGATION`, `COMBINED_GNSS` and `LORAN`;
`NavStatus.UNDERWAY`, `TOWING_ASTERN` and
`PUSHING_AHEAD_OR_TOWING_ALONGSIDE`; `AtonType.RACON_OR_MATON` and
`FIXED_STRUCTURE`. An old name raises `AttributeError`, and the ints
are unchanged. A code that was `FieldState.Invalid(code)` and is now a
value has `{"kind": "value", "value": code}` in
`dataclasses.asdict()`, where it had `{"kind": "invalid", "code": code}`.

`PositionReportA` and `PositionReportB` gain `transmit_power` (a
`TransmitPower`, default `HIGH`), `StaticDataB24B` gains
`vdes_capabilities` (a `VdesCapabilities`, default `AIS_ONLY`) and
`AidToNavigationReport` gains `label` (a `FieldState[str]`, default
not available). `StaticDataB24B` also gains `manufacturer_id` (a
`marlin.ais.ManufacturerId`, default every member not available), as in
[Type 24 Part B has a manufacturer ID](#type-24-part-b-has-a-manufacturer-id).
Each stands where the Rust field stands: `transmit_power` before `raim`
and before `class_b_cs_flag`, `label` after `name`, `manufacturer_id`
after `vendor_id`, `vdes_capabilities` last.

A field in the middle of a signature is why the constructor of a
message now takes its arguments by keyword only
([ADR-0030](adr/0030-a-binding-class-that-can-grow-takes-its-fields-by-keyword.md)):

```python
# 0.3
Hdt(b"HE", 12.5)
AisMessage(False, "type1", body)
St0601(1_700_000_000_000_000)

# 0.4: each of those raises TypeError
Hdt(talker=b"HE", heading_true_deg=12.5)
AisMessage(is_own_ship=False, type_tag="type1", body=body)
St0601(timestamp_us=1_700_000_000_000_000)
```

That holds for the body classes of `marlin.ais` with `Other`, for
`AisMessage`, for `Gga`, `Gll`, `Hdg`, `Hdt`, `Rmc`, `Vtg`, `Unknown`,
`Psxn` and the three bodies of `Prdid`, and for `marlin.klv.St0601`. The
factories of `Prdid` follow: `Prdid.raw(fields=[...])`. A call by
keyword is unchanged, and stays so when a later version adds a field.
`UtcTime`, `UtcDate`, `Dimensions`, `Eta`, `ManufacturerId`, `ShipType`,
`BitReader` and the variant classes (`FieldState.Value(1)`) take
positional arguments as they did: none can gain a field.

The dataclass mirrors of the classes that became keyword-only, and of
`Ttm`, `Tll`, `Prdid`, `RawSentence` and `TagBlock`, follow. A mirror
built by position raises `TypeError`, and so does a class pattern that
names no field:

```python
match to_dataclass(message):
    # 0.3
    case marlin.dataclasses.Hdt(talker, heading): ...
    # 0.4
    case marlin.dataclasses.Hdt(talker=talker, heading_true_deg=heading): ...
```

The new fields stand in the mirrors where they stand in the
constructors, so `dataclasses.astuple()` and the order of
`dataclasses.fields()` move for the four classes above. Read a field by
name: a later version can add another, with a default.

Four names of `marlin.ais` are spelled as ITU-R M.1371 spells them, as
in Rust: `ManoeuvreIndicator` for `ManeuverIndicator`,
`special_manoeuvre` for `special_maneuver` (the keyword and the
property of `PositionReportA`, and the field of its dataclass mirror),
`NavStatus.RESTRICTED_MANOEUVRABILITY` for `RESTRICTED_MANEUVERABILITY`
and `NavStatus.CONSTRAINED_BY_DRAUGHT` for `CONSTRAINED_BY_DRAFT`. The
ints are unchanged. JSON written from `dataclasses.asdict()` has the
key `special_manoeuvre` where it had `special_maneuver`.

`marlin.klv.decode` and `precision_timestamp_us` raise `KlvDecodeError`,
a new subclass of `KlvError`, where 0.3 raised `KlvError` itself: an
`except KlvError` still catches it, and a check of the exact class,
`type(e) is KlvError`, is now false.

`marlin.klv.decode` reads a repeated scaled tag or Tag 65 as Rust does: the
property is
`FieldState.Invalid(None)` and `St0601.unknown` holds every occurrence
as `(tag, bytes)`, in wire order. For a repeated Tag 1 or Tag 2 it
raises `KlvDecodeError` with the new `variant` `"repeated_tag"`; the
message names the tag. For a set with an item after Tag 1 it raises
`"missing_checksum"`.

`marlin.klv.decode` and `precision_timestamp_us` take exactly one
packet, as in Rust. `KlvDecodeError.variant` is `"trailing_bytes"` for
bytes after the end the outer length declares and `"item_overrun"` for
an item that runs past it. The error has no attribute for the offset;
the message carries it.

`marlin.klv.decode` reads a tag of 128 or above, as Rust does, and
`St0601.unknown` holds it under its number: `(130, b"...")`. A tag was
an `int` and is one still, so no annotation changes. A tag with a
leading `0x80` byte, or above 2**32 - 1, raises `KlvDecodeError` with
the new `variant` `"bad_tag"`. `marlin.klv.tag_name` takes a number up
to 2**32 - 1 and returns `None` for one no typed tag has, where a number
above 255 raised `OverflowError`; one above 2**32 - 1 still does.

`marlin.ais.AisMessage()` raises `ValueError` for a `type_tag` that is
not one of the fourteen `marlin.ais.TypeTag` strings, where 0.3 took any
`str`: `"type1"`, `"type2"`, `"type3"`, `"type4"`, `"type5"`, `"type9"`,
`"type11"`, `"type18"`, `"type19"`, `"type21"`, `"type24a"`, `"type24b"`,
`"type27"` and `"other"`. A message from a parser has the `type_tag` it
had. The stub types the argument and the property as `TypeTag`, and the
dataclass mirror types its field with it, where each said `str`. So a
variable passed as `type_tag` is annotated `TypeTag` to pass a type
check.

The constructor holds the message body and the pair too. It raises
`TypeError` for a `body` that is no instance of a body class, and
`ValueError` for a `type_tag` that the class of the body does not take:
a `PositionReportA` takes `"type1"`, `"type2"` or `"type3"`, a
`BaseStationReport` takes `"type4"` or `"type11"`, and every other body
class takes one type tag. Code that builds a message from
another passes its type tag through:

```python
# 0.3: a type tag written out, over whatever body the message has
flipped = AisMessage(not m.is_own_ship, "type1", m.body)

# 0.4
flipped = AisMessage(
    is_own_ship=not m.is_own_ship,
    type_tag=m.type_tag,
    body=m.body,
    repeat_indicator=m.repeat_indicator,
)
```

`to_dataclass` no longer raises for an `AisMessage` whose body is no
message body, since none can be built. The constructor does not hold
the repeat indicator to 0 to 3, and it checks nothing the body holds
([ADR-0028](adr/0028-a-python-constructor-checks-the-kind-of-an-argument-not-the-range-of-its-wire-field.md)).

`marlin.nmea.Nmea0183DecodeError` replaces `marlin.nmea.DecodeError`:
the exception has the name of the Rust enum it binds, as `EnvelopeError`
and `KlvDecodeError` have (ADR-0010). What raises it and its message are
unchanged; a `repr()` and a traceback print the new name. The old name
is gone, with no deprecated alias:

```python
# 0.3
from marlin.nmea import DecodeError

# 0.4
from marlin.nmea import Nmea0183DecodeError
```

An import of the old name raises `ImportError`. Read as an attribute,
`nmea.DecodeError` raises `AttributeError`, and in an `except` clause
only when an exception reaches that clause. The `AttributeError` then
replaces that exception, whichever it is, one the handler would have
let pass included. Search for the name; a type checker reports it too.

The ten sentence decoders of `marlin.nmea`, `decode_gga` to
`decode_prdid`, raise `Nmea0183DecodeError` for a sentence of another
sentence type, as in
[A sentence decoder takes its own sentence type](#a-sentence-decoder-takes-its-own-sentence-type).
The exception has a `variant` to tell its two reasons apart:

```python
raw = parse(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47")

# 0.3: Hdt(talker=b'GP', heading_true_deg=FieldState.Value(123519.0))
# 0.4: Nmea0183DecodeError: expected sentence type HDT, got GGA
try:
    hdt = decode_hdt(raw)
except Nmea0183DecodeError as e:
    if e.variant == "wrong_sentence_type":
        raise  # the wrong decoder was called
    ...  # "not_enough_fields": the sentence is cut short
```

`decode`, `decode_with` and `Nmea0183Parser` pick the decoder by the
sentence type and raise only `"not_enough_fields"`. A `RawSentence` is
read-only in Python, so a sentence that carries a standard layout under
another address cannot be given to the decoder of the layout.

The `latitude_deg` and `longitude_deg` of `Gga`, `Gll`, `Rmc` and `Tll`
follow
[A latitude or longitude is read in the form of the standard](#a-latitude-or-longitude-is-read-in-the-form-of-the-standard):
text in another form is `FieldState.Invalid(None)`, and
`RawSentence.fields` has the bytes. A value can differ in its last
place, so a comparison with `==` against a number that 0.3 printed can
fail:

```python
gga = decode_gga(parse(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47"))

# 0.3: 48.11729999999999
# 0.4: 48.1173
gga.latitude_deg.value
```

The `deviation_deg` and `variation_deg` of `Hdg` and the
`magnetic_variation_deg` of `Rmc` follow
[The magnitude of a paired field has no sign](#the-magnitude-of-a-paired-field-has-no-sign):
a magnitude with a sign is `FieldState.Invalid(None)`, and
`RawSentence.fields` has the bytes.

The headings, courses and bearings of `Hdt`, `Hdg`, `Rmc`, `Vtg`, `Ttm`
and the two typed `Prdid` classes, and the deviation and variation of
`Hdg` and `Rmc`, follow
[An angle is read within the range of its quantity](#an-angle-is-read-within-the-range-of-its-quantity):
a number outside the range is `FieldState.Invalid(None)`. A constructor
takes any number, as before.

`Hdt.heading_true_deg`, the two courses and the two speeds of `Vtg`,
and `Gga.altitude_m` and `Gga.geoid_separation_m` follow
[A number is a value only beside its defined field](#a-number-is-a-value-only-beside-its-defined-field):
beside another letter the property is `FieldState.Invalid(code)` with
the byte of that letter, and beside an empty field it is
`FieldState.Invalid(None)`. `RawSentence.fields` has the bytes.

`AisParser.one_shot` and `AisParser.streaming` take `clock` by keyword
alone, and `None` is not a clock mode. In 0.3 `clock=None` meant
`"auto"`; beside `timeout_ms=None`, which turns an age limit off, it
read as "no clock". Leave `clock` out for the auto clock, and name it
for the manual one:

```python
# 0.3
AisParser.streaming(60_000, clock=None)
AisParser.streaming(60_000, "manual")

# 0.4
AisParser.streaming(60_000)
AisParser.streaming(60_000, clock="manual")
```

Each of the two 0.3 calls raises `TypeError` in 0.4, as a `None` passed
by position does, and a type checker reports them.

`BitReader.string` stops at the end of the payload, as in
[A `BitReader` string stops at the end of the payload](#a-bitreader-string-stops-at-the-end-of-the-payload):
`BitReader(bytes([0x04, 0x20]), 12).string(4)` is `"AB"`, where it was
`"AB@@"`. Code that relies on the length pads the result, as in
`reader.string(4).ljust(4, "@")`. In 0.3 a count that no allocation
could meet, as in `string(10**15)`, ended the interpreter.

`BitReader.u` and `BitReader.i` raise `ValueError` for a width above
64, as in `u(100)`, and read nothing: the cursor stays where it was. In
0.3 such a read returned the first 64 bits and moved the cursor by the
whole width, so the bits past the 64th were never read. Code that reads
a wider field reads it in parts:
`(reader.u(64) << 36) | reader.u(36)` is the 100-bit number.

The bindings are built on PyO3 0.30, where 0.3 was built on 0.27. A
build from the source distribution needs Rust 1.85, where it needed
1.82; a wheel needs no Rust.

The `TypeError` for an argument of the wrong type has the wording of
PyO3 0.30, and a message that started with the name of the argument no
longer does:

```python
PositionReportA(navigation_status="moored")
# 0.3: 'str' object cannot be cast as 'NavStatus'
# 0.4: 'str' object is not an instance of 'NavStatus'

Hdt(talker=5)
# 0.3: argument 'talker': 'int' object cannot be cast as 'bytes'
# 0.4: 'int' object is not an instance of 'bytes'
```

Where the message named the argument, as for `talker`, the name is in
a note of the exception on Python 3.11 and later, which a traceback
prints below the message; on Python 3.10 nothing names it. For an
argument that takes a field state, as `navigation_status` does, the
message never named the argument, and no note names it. Code that reads
the message of such a `TypeError` reads the new wording.

An exception names the module it is imported from, where every one
named `_core`:

```python
type(error).__module__
# 0.3: '_core'
# 0.4: 'marlin.envelope', for an EnvelopeError
```

A traceback or a log line that read `_core.EnvelopeError: ...` reads
`marlin.envelope.EnvelopeError: ...`. This changes `__module__` alone:
neither `__name__` nor `str(error)`.
