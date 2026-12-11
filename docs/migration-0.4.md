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
`OneShot` no longer lets a frame with no whole sentence cost the next
one; see
[`OneShot` and frames with no whole sentence](#oneshot-and-frames-with-no-whole-sentence).
`AisMessage` gains the repeat indicator and becomes `#[non_exhaustive]`;
see
[`AisMessage` carries the repeat indicator](#aismessage-carries-the-repeat-indicator).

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
| Fragment 1 with every slot full              | `ReassemblyTimeout`         | an `Evicted` record                                  |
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

| Input                                                                              | 0.3                                            | 0.4                                                |
| ---------------------------------------------------------------------------------- | ---------------------------------------------- | -------------------------------------------------- |
| Stream starts inside a TAG block                                                   | nothing, for the rest of the stream            | `MalformedTagBlock`, then every sentence           |
| Truncated sentence, then a good one                                                | `ChecksumMismatch`; the good one is lost       | `MissingChecksumDelimiter`, then the good one      |
| Line end in place of a checksum digit                                              | `InvalidChecksumDigits`; may take the next `$` | `InvalidChecksumDigits`; the next sentence is kept |
| Closed TAG block with no sentence directly after it, malformed or followed by junk | nothing                                        | `MalformedTagBlock`                                |

A well-formed TAG block that closes before a line end or before another
TAG block is skipped without an error in both versions: NMEA 0183 4.10
allows a TAG block with no sentence after it, and several TAG blocks
before one sentence. Such a sentence is yielded with the last of them.
A malformed TAG block directly before its sentence costs that sentence a
`MalformedTagBlock` in both versions.

The first sentence of a stream that starts inside a TAG block is yielded
with `tag_block: None`, since its TAG block was cut. When that sentence
has further TAG blocks after the cut one, each yields a
`MalformedTagBlock` too, and the sentence still has none. A caller that
reads `c:` or `g:` from the TAG block already handles a sentence without
one.

A loop that counts envelope errors as a feed-quality signal sees more of
them on a feed with truncated sentences, and one or more at the start of
a connection that opens inside a TAG block.

NMEA 0183 reserves `$`, `!` and `\`, so a conforming sentence holds none
in a field. A non-conforming one that does is no longer yielded by
`Streaming`; `OneShot` still accepts it, because the datagram marks where
the sentence ends.

## `OneShot` and frames with no whole sentence

`marlin_nmea_envelope::OneShot` ends the frame at the pull (ADR-0012).
`next_sentence` answers for the bytes fed since its last answer and
releases them, so a frame never joins the next one. "Frame" is the entry
of that name in [`GLOSSARY.md`](../GLOSSARY.md). The typed parsers wrap
the errors as `AisError::Envelope` and `Nmea0183Error::Envelope`.

| Frame                                  | 0.3                                                                                  | 0.4                                                |
| -------------------------------------- | ------------------------------------------------------------------------------------ | -------------------------------------------------- |
| Truncated sentence                     | `None`; the next frame is lost to `ChecksumMismatch`                                 | `MissingChecksumDelimiter`; the next frame is kept |
| Ends in the checksum digits            | `None`; the next frame is lost to `InvalidChecksumDigits`                            | `InvalidChecksumDigits`; the next frame is kept    |
| TAG block that never closes            | `None`, and for every later frame until one has a `\`                                | `MalformedTagBlock`; the next frame is kept        |
| A terminator alone                     | `None`; the next frame is lost to `MissingStartDelimiter`                            | `None`; the next frame is kept                     |
| One TAG block and no sentence          | `None`; the next frame's sentence is yielded with it, or lost to `MalformedTagBlock` | `None`; the next frame is kept                     |
| Two or more TAG blocks and no sentence | `MalformedTagBlock`                                                                  | `None`                                             |

A loop that feeds one frame and pulls until `None` needs no change. It
sees an error where a frame was merged into the next without one.

Code that fed one frame in two parts with a pull between them no longer
gets its sentence: each pull answers for the part fed before it, as a
frame of its own. Feed both parts, then pull: feeds made before a pull
are joined into one frame, as before.

`parse` answers as `OneShot` does for the same bytes, with one
exception: for input with no sentence in it, blank or holding only TAG
blocks, `parse` returns `MissingStartDelimiter` where `OneShot` yields
`None`. `parse` returns `MalformedTagBlock` for a TAG block with
something other than a sentence or another TAG block after it, where it
returned `MissingStartDelimiter`.

`OneShot` and `parse` now accept several TAG blocks before one sentence
and return the sentence with the last of them, as `Streaming` does.
`OneShot` answered `MalformedTagBlock` for such a frame.

## `EnvelopeError::Truncated` is removed

`OneShot`, `Streaming` and `parse` never returned
`EnvelopeError::Truncated`, so a match arm that names it never ran. Code
that names the variant no longer compiles; delete the arm.

## `RawSentence::tag_block` is a `TagBlock`

`RawSentence::tag_block` was `Option<&[u8]>` and is `Option<TagBlock>`.
The bytes it held are `TagBlock::content`:

```rust
// 0.3
if let Some(bytes) = sentence.tag_block { read_c(bytes) }

// 0.4
if let Some(tag_block) = sentence.tag_block {
    if !tag_block.checksum_ok { /* drop or count, the caller's choice */ }
    let station = tag_block.source();     // s:, as sent
    let time = tag_block.unix_time();     // c:, seconds or milliseconds
}
```

A TAG block whose checksum mismatches is accepted as before (ADR-0006);
`checksum_ok` is how a strict caller learns of it. `source()`,
`unix_time()` and `fields()` parse on request and read the fields
whether or not the checksum matched. Code that builds a `RawSentence` by
hand builds the `TagBlock` too; both have public fields only.

`Streaming::clear()` is new: a caller that feeds one datagram at a time
calls it after pulling every sentence, where it had to build a new
`Streaming`. It returns the number of unconsumed bytes it dropped: a
count above zero then means the datagram ended inside a sentence or a
TAG block.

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

## Python

`marlin.ais.ReassemblyError` is raised once per discarded partial, with
the cause and the fragment count in its message; it has no new
attributes. A replaced partial raises where it was silent, so
`iter(strict=True)` stops on it, and a fragment out of order on an open
partial raises twice.

A streaming parser raises `EnvelopeError` for each unfinished sentence
described above, so `iter(strict=True)` stops on a truncated sentence and on a
connection that opens inside a TAG block.

`OneShotParser.next_sentence()` raises `EnvelopeError` for a frame with
a truncated sentence, where it returned `None`, and the frame after it
is parsed on its own. `iter(strict=True)` on a one-shot parser stops on
such a frame. `parse()` raises `"malformed_tag_block"` for a TAG block
with something other than a sentence or another TAG block after it.

`RawSentence.tag_block` is still `bytes | None`. Three properties are
new, `tag_block_checksum_ok`, `tag_block_source` and
`tag_block_unix_time`, and `as_dict()` and the dataclass mirror have the
same three keys, so a consumer that compares whole dicts sees them,
and code that builds `marlin.dataclasses.RawSentence` itself passes the
three new fields.
`StreamingParser.clear()` is new, and returns the same count.

`AisMessage.repeat_indicator` is new. The constructor takes it as an
optional fourth argument, so existing calls work. `repr()` shows it, and
the dataclass mirror has the field, so a consumer that compares whole
dicts sees one more key. A 6- or 7-bit payload of a type with no
binding class raises `AisError`, where it gave an `Other`.
