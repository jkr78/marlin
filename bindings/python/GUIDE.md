# marlin-py — usage guide

Five patterns covered below: sync streaming, asyncio integration,
per-protocol filtering, context managers, and dataclass serialisation.
Examples use real bytes (files, sockets, captured logs).

For install steps, see `README.md`. For exact signatures, read the type
stubs in `python/marlin/*/__init__.pyi`.

---

## 1. Streaming with the iterator protocol

Feed bytes in chunks. Iterate for completed sentences. A sentence split
across `feed()` calls is yielded whole, so chunk boundaries don't
matter.

```python
from marlin.envelope import StreamingParser

parser = StreamingParser()

with open("capture.nmea", "rb") as f:
    while chunk := f.read(4096):
        parser.feed(chunk)
        for sentence in parser:
            talker = sentence.talker.decode() if sentence.talker else ""
            print(talker, sentence.sentence_type, sentence.checksum_ok)
```

`for ... in parser` drains every sentence framed since the last drain.
Call `feed()` to push more bytes, then iterate again. One parser handles
the whole input source.

### A device that sends no checksum

A parser requires a checksum on every sentence: one with none is an
`EnvelopeError` with the variant `"missing_checksum_delimiter"`, which
an `AisParser` raises as the cause of an `AisError`. Some devices send
none. For such a device, build the parser with the checksum policy
`ChecksumPolicy.OPTIONAL`:

```python
from marlin.envelope import ChecksumPolicy, StreamingParser

parser = StreamingParser(checksum=ChecksumPolicy.OPTIONAL)
parser.feed(b"$GPGGA,123519\r\n$GPGGA,123519*77\r\n")

for sentence in parser:
    print(sentence.sentence_type, sentence.checksum_ok)  # GGA False, GGA True
```

`checksum_ok` is `False` for a sentence that has no checksum. A checksum
that is there must still match, and a wrong one is an error under either
policy. Three things follow from a sentence having no `*` to end it:

- A streaming parser yields it when its line end arrives, a CR or an LF.
  When the next sentence follows it with no line end between them, it is
  not yielded and is `"missing_checksum_delimiter"`. When the stream
  ends with no line end after it, it is not yielded either: feed a line
  end after the last bytes of such a stream. The `marlin.aio` helpers
  end at the end of the stream without it.
- A one-shot parser takes the first line of the frame, or all of a frame
  that has no line end.
- A sentence that was cut short before its `*` is yielded: by a
  streaming parser when its line end still arrived, by a one-shot
  parser always. A typed parser refuses it when too few fields are
  left, and cannot tell when the cut fell later.

`AisParser.one_shot`, `AisParser.streaming`, `Nmea0183Parser.one_shot`
and `Nmea0183Parser.streaming` take the same keyword argument.
`marlin.envelope.parse` and `parse_line` take none and require the
checksum.

The checksum policy says what a parser yields. Lenient and strict
iteration say what happens to a failure, and the two are chosen apart:
`parser.iter(strict=True)` on a parser built with
`ChecksumPolicy.OPTIONAL` yields a sentence with no checksum and raises
for one whose checksum is wrong.

### TAG blocks and lines

A sentence carries every NMEA 4.10 TAG block that stood directly before
it, in the order sent, as `sentence.tag_blocks`. It has a length, an
integer index and iteration, takes no slice (`tuple(...)` gives one
that does), and is empty for a sentence without a TAG block:

```python
for sentence in parser:
    tag_blocks = sentence.tag_blocks
    if not tag_blocks.checksums_ok:
        continue  # the caller's choice: the parser rejects nothing for it
    source = tag_blocks.source     # the last s: sent, as bytes
    time = tag_blocks.unix_time    # the last c:, seconds or milliseconds
    for tag_block in tag_blocks:
        print(tag_block.content, tag_block.checksum_ok)
```

A relay adds its TAG block after the ones that were there. On a relayed
sentence `tag_blocks.source` is the relay's, and the receiver that heard
the message is `tag_blocks[0].source`.

Some feeds send TAG blocks with no sentence after them: as a line of a
`g:` group, or to carry a time for the sentence on the next line. Such a
lone TAG block run holds no sentence, so `for sentence in parser` skips
it. `parser.lines()` yields it between the sentences, as a `TagBlocks`:

```python
from marlin.envelope import StreamingParser, TagBlocks

parser = StreamingParser()
parser.feed(chunk)
lone_run = None
for line in parser.lines():
    if isinstance(line, TagBlocks):
        lone_run = line            # keep it for the sentence that follows
    else:
        handle(line, lone_run)     # a RawSentence
        lone_run = None
```

The parser links no lines: a lone run is not attached to the sentence
after it, and the lines of a TAG block group are not assembled by it.
`next_line()` and `parse_line()` are the single-pull forms of
`lines()`, and `marlin.envelope.Line` is the type alias for what all
three yield.

A `TagBlockGroupAssembler` assembles the TAG block groups, the lines
that a `g:` field links. A sender gives `s:` and often `c:` once for a
group, so the second fragment of a grouped AIS message has neither in
its own TAG block. Feed the assembler every line the parser yields (the
line itself, never the `tag_blocks` of a sentence):

```python
from marlin.envelope import (
    EnvelopeGroupError, Grouped, StreamingParser, TagBlockGroupAssembler,
)

parser = StreamingParser()
assembler = TagBlockGroupAssembler()
parser.feed(chunk)
for line in parser.lines():
    try:
        answer = assembler.feed(line)
    except EnvelopeGroupError as error:
        log(error.variant)         # the line claims a group it cannot join
    else:
        match answer:
            case Grouped.NotGrouped():
                handle(line)       # no g: field, a line on its own
            case Grouped.Held():
                pass               # waits for the rest of its group
            case Grouped.Complete(group):
                for member in group.lines:
                    handle_grouped(member, group.source, group.unix_time)
    # A fed line can give up an open group: take the records every time.
    while (record := assembler.take_discard()) is not None:
        log(record.cause, record.code, len(record))
```

A group comes back whole with its last line, as a `TagBlockGroup`:
`lines` are its lines as the parser yielded them, and `source`,
`unix_time`, `fields` and `checksums_ok` read across all of them, the
last `s:` and `c:` winning. The lines of a group arrive in order; a
line that is out of order, not the one its group expects next, raises
`EnvelopeGroupError` and the open group is given up. A first line is
never out of order. Every group that is given up is a `DiscardedGroup`
from `take_discard()`, with its `cause` (`"replaced"`, `"timed_out"`,
`"evicted"` or `"out_of_order"`) and the `lines` it held. A later
version can add a `cause` string, and that is not a breaking change.
End a chain or a `match` over the causes with a branch for one it does
not name. NMEA 0183 rules that no line of a group is used unless the
whole group is; the lines are handed back all the same, and following
the rule means dropping them. The records wait in a queue with no
limit, so take them after every `feed` and every `tick`.

The assembler holds 16 open groups and takes 16 lines in one group
unless `max_open_groups` and `max_lines` say otherwise. It reads no
clock: with `timeout_ms` set, `assembler.tick(now_ms)` discards the
open groups that waited longer than that for their next line. A group
is known by its group code alone, so one assembler takes the lines of
one sender. The answers, the groups and the records compare and hash
by what they hold, and none of them has a dataclass mirror: convert the
lines of a group one by one. `grouping()` on a `TagBlocks` or a
`TagBlock` reads a `g:` field without an assembler, as a `Grouping`
with `line`, `total` and `code`.

---

## 2. Asyncio integration

`marlin.aio` provides three helpers that turn each parser type into an
async iterator over an `asyncio.StreamReader`:

```python
import asyncio
from marlin.aio import aiter_sentences

async def consume(host: str, port: int) -> None:
    reader, _ = await asyncio.open_connection(host, port)
    async for sentence in aiter_sentences(reader):
        handle(sentence)

asyncio.run(consume("ais.example.com", 4001))
```

Use `aiter_nmea_messages` for typed NMEA output and `aiter_ais_messages`
for typed AIS. All three accept an optional `parser=` keyword if you
need to inject a pre-configured parser (custom `DecodeOptions`, manual
AIS clock, etc.).

Each `feed()` call inside the helper costs microseconds, so the event
loop yields on `await reader.read()` between chunks. Other coroutines
run on schedule.

For full control over the read loop, drive the sync parser directly:

```python
parser = StreamingParser()
while chunk := await reader.read(4096):
    parser.feed(chunk)
    for sentence in parser:
        handle(sentence)
```

If you ever feed multi-megabyte chunks where parsing shows up on a
profiler, wrap the call with `await asyncio.to_thread(parser.feed,
chunk)`. Typical TCP feeds of NMEA or AIS run at kbit/s and never reach
that point.

---

## 3. Choose the right parser

marlin ships three parsers at different abstraction levels. Pick by the
kind of message you want to consume.

### NMEA only, typed messages

```python
from marlin.nmea import Nmea0183Parser, Gga, Vtg, Hdt

parser = Nmea0183Parser.streaming()

while chunk := source.read(4096):
    parser.feed(chunk)
    for msg in parser:
        if isinstance(msg, Gga):
            print(f"fix: {msg.latitude_deg.value}, {msg.longitude_deg.value}")
        elif isinstance(msg, Vtg):
            print(f"speed: {msg.speed_kn.value} kn")
        elif isinstance(msg, Hdt):
            print(f"heading: {msg.heading_true_deg.value}°")
```

`Nmea0183Parser` decodes GGA, GLL, HDG, HDT, RMC, TLL, TTM, VTG, PSXN,
and PRDID into typed classes. Anything it doesn't recognise, AIVDM
included, surfaces as `Unknown`, which holds the talker and the
sentence type and none of the fields. Match `Unknown` to see what else
a feed sends, or skip it if you only care about typed messages. To
read such a sentence, pull it from a `marlin.envelope` parser, as in
[section 1](#1-streaming-with-the-iterator-protocol).

The list can grow. A later version can decode a sentence type that is
`Unknown` today into a message class, and that is not a breaking
change: read `Unknown` as "not decoded by this version". End an
`isinstance` chain or a `match` over the message classes with a branch
for a class it does not name.

Every decoded field of a message is a `marlin.field.FieldState`.
`.value` is `None` unless the field holds a value. To tell not
available (the sender left the field empty) from invalid (the decoder
could not read it), `match` on the variant class:

```python
from marlin.field import FieldState

match msg.latitude_deg:
    case FieldState.Value(lat):
        print(f"lat {lat}")
    case FieldState.NotAvailable():
        print("no position")
    case FieldState.Invalid(code):
        print(f"unreadable latitude ({code})")
    case _:
        pass
```

A field state is always truthy, `FieldState.NotAvailable()` included:
`if msg.latitude_deg:` never branches. Test `.value`, or the state.
A bad field never raises; `Nmea0183DecodeError` means that the sentence
has fewer fields than its decoder's floor (`variant`
`"not_enough_fields"`). A sentence decoder called directly, such as
`decode_gga`, raises it too for a sentence of another sentence type
(`variant` `"wrong_sentence_type"`); `decode` and the parser pick the
decoder by the sentence type and never do.

For a specific PSXN or PRDID hardware dialect, pass `DecodeOptions`:

```python
from marlin.nmea import Nmea0183Parser, DecodeOptions, PrdidDialect

opts = DecodeOptions().with_prdid_dialect(PrdidDialect.PITCH_ROLL_HEADING)
parser = Nmea0183Parser.streaming(options=opts)
```

### AIS only, typed AisMessage

```python
from marlin.ais import AisParser, PositionReportA, StaticAndVoyageA

parser = AisParser.streaming()

while chunk := source.read(4096):
    parser.feed(chunk)
    for msg in parser:
        body = msg.body
        if isinstance(body, PositionReportA):
            print(f"MMSI {body.mmsi}: {body.latitude_deg.value}, {body.longitude_deg.value}")
        elif isinstance(body, StaticAndVoyageA):
            print(f"MMSI {body.mmsi}: {body.vessel_name.value}")
```

AIS adds the over-range state: a speed of 102.2 kn or more is
`FieldState.AtLeast(102.2)`, and `.value` is `None` for it. `match` to
keep the bound, and read a status-carrying field through its own
variant classes:

```python
from marlin.ais import RateOfTurn

match body.speed_over_ground_kn:
    case FieldState.Value(sog):
        print(f"{sog} kn")
    case FieldState.AtLeast(bound):
        print(f"{bound} kn or more")
    case _:
        pass

match body.rate_of_turn:
    case FieldState.Value(RateOfTurn.DegPerMin(rate)):
        print(f"{rate} deg/min")
    case FieldState.Value(RateOfTurn.NoIndicator(direction)):
        print(f"turning {direction}, no indicator")
    case _:
        pass
```

Lenient iteration over an `AisParser` skips the sentences that are not
AIS, so you only see AIS messages. The parser also handles
multi-fragment reassembly: a Type 5 split across two `!AIVDM` sentences
arrives as a single `AisMessage`.

The `body` property holds the message body. `msg.type_tag` is one of
the `marlin.ais.TypeTag` strings, such as `"type1"`, `"type5"` or
`"type21"`, for filtering without `isinstance`.

A message that the bindings do not decode has an `Other` body and the
type tag `"other"`: a message of a message type with no body class, or
a Type 24 with a reserved part number. `msg_type` is its message type,
`raw_payload` its payload with the armor removed, and `total_bits` the
length of that payload in bits. A later version can decode such a
message type into a body class other than `Other`, with a new `TypeTag`
string, and that is not a breaking change: the message no longer
arrives as `Other`. End a chain over the body classes or the type tags
with a branch for one it does not name.

`BitReader` reads the fields of such a payload. This reads the start of
a Type 8, the binary broadcast message:

```python
from marlin.ais import BitReader, Other

if isinstance(body, Other) and body.msg_type == 8 and body.total_bits >= 56:
    reader = BitReader(body.raw_payload, body.total_bits)
    reader.skip(6)                           # message type
    reader.skip(2)                           # repeat indicator
    mmsi = reader.u(30)
    reader.skip(2)                           # spare
    designated_area_code = reader.u(10)
    function_identifier = reader.u(6)
```

- The reader starts at the first bit of the payload, so the message
  type, the repeat indicator and the MMSI come before the other fields.
- `skip(n)` passes over `n` bits and reads none of them, and
  `position()` is how far the cursor is from the first bit.
- `u(n)` and `i(n)` read 64 bits at most: a larger `n` raises
  `ValueError` and reads nothing. Read a wider field in parts. A skip
  has no such limit.
- A `u`, `i` or `b` read past the end of the payload returns zeros and
  raises nothing, and an `Other` body can be shorter than the layout of
  its message type. Compare `total_bits` with the length of the layout,
  as above, or ask `remaining()` before a field that may not be there.
- The reader returns the integer as sent. The scale is yours to apply,
  and so are the not-available codes, such as a longitude of 181°.
- `string(chars)` reads 6-bit characters, stops at the end of the
  payload and keeps the `@` padding: trim `@` and spaces.

For deterministic replay or tests that patch `time`, set
`clock="manual"` and drive the clock yourself:

```python
parser = AisParser.streaming(timeout_ms=60_000, clock="manual")

for now_ms, chunk in replay_log():
    parser.feed(chunk)
    parser.tick(now_ms=now_ms)
    for msg in parser:
        ...
```

In this mode the binding makes zero `time.monotonic_ns()` calls, which
is why a test that patches `time` still gets reproducible
fragment-timeout behaviour.

Reassembly holds a partial, a message whose fragments have not all
arrived, by its channel and sequential id, and a parser holds up to 16
of them. These errors say when fragments were not decoded, each skipped
by lenient iteration and raised by `iter(strict=True)` and
`next_message()`:

- `ReassemblyError`: a fragment is out of order. Its number is not the
  next one of the partial open on its channel and sequential id, its
  fragment count differs from the partial's, or no partial is open for
  it. A repeated fragment (2 again while 3 is expected) is out of order
  too. A first fragment never is.
- `PartialDiscardedError`, a subclass of `ReassemblyError`: a partial
  was discarded before it completed, and none of its fragments was
  decoded. `partial` is the discard record, a `DiscardedPartial` with
  its `cause`, the count of `fragments` it held, its `channel` and its
  `sequential_id`.

The `cause` of a `DiscardedPartial` is one of four strings:

- `"replaced"`: a new first fragment arrived on its channel and
  sequential id.
- `"timed_out"`: it waited longer than `timeout_ms` for its next
  fragment. No partial times out unless `timeout_ms` is given.
- `"evicted"`: it was the oldest of 16 when a new partial opened.
- `"out_of_order"`: a fragment out of order arrived on its channel and
  sequential id.

A later version can add a `cause` string, and that is not a breaking
change. End a chain or a `match` over the causes with a branch for one
it does not name.

A fragment out of order that finds a partial open raises twice: a
`ReassemblyError` for the fragment and a `PartialDiscardedError` for
the partial, whose `fragments` leaves that fragment out. To see every
error, pull with `next_message()` until it returns `None`, and catch
the subclass first:

```python
from marlin.ais import (
    AisError, AisParser, PartialDiscardedError, ReassemblyError,
)

parser = AisParser.streaming(timeout_ms=60_000)

while chunk := source.read(4096):
    parser.feed(chunk)
    while True:
        try:
            msg = parser.next_message()
        except PartialDiscardedError as error:
            record = error.partial
            log(record.cause, record.fragments, record.channel)
        except ReassemblyError:
            log("a fragment out of order")
        except AisError:
            pass                   # not an AIS sentence, or a bad one
        else:
            if msg is None:
                break              # nothing more until the next feed
            handle(msg)
```

A `for` loop over `iter(strict=True)` ends at the error it raises;
`next()` on the iterator again, or a new loop, goes on after it.

A feed that puts a TAG block before its sentences says there which
receiver heard a message (`s:`) and when (`c:`). `for msg in parser`
and `next_message()` yield the message alone. `tagged()` and
`next_tagged_message()` yield a `TaggedAisMessage`, the message with
the TAG blocks of the lines that carried it:

```python
from marlin.ais import AisParser

parser = AisParser.streaming()

while chunk := source.read(4096):
    parser.feed(chunk)
    for tagged in parser.tagged():
        receiver = tagged.tag_blocks.source      # the last s:, or None
        heard_at = tagged.tag_blocks.unix_time   # the last c:, or None
        handle(tagged.message, receiver, heard_at)
```

`tag_blocks` is a `marlin.envelope.TagBlocks`, read as in
[TAG blocks and lines](#tag-blocks-and-lines). For a message of several
fragments it holds the TAG blocks of all of them, in the order sent.

Some feeds link lines into a TAG block group with a `g:` field and send
`s:` and `c:` on one line of it. The tagged pull assembles the groups:
the lines of a group are held until its last line arrives, and each
message of the group comes with the TAG blocks of every line of it. A
group is used whole or not at all. These errors say when a line was not
decoded for that, each skipped by lenient iteration and raised by
`tagged(strict=True)` and `next_tagged_message()`:

- `EnvelopeGroupError`: the line cannot join the group its `g:` field
  claims. `variant` says why.
- `GroupDiscardedError`: an open group was discarded. `group` is the
  discard record, a `DiscardedGroup` with its `cause`, its group code
  and the lines the group held.

The tagged pull raises the reassembly errors too, from
`tagged(strict=True)` and `next_tagged_message()`.

The keyword arguments `max_open_groups`, `max_group_lines` and
`group_timeout_ms` set the limits of the groups, as the arguments of
`TagBlockGroupAssembler` do; one clock serves `timeout_ms` and
`group_timeout_ms`. `next_message()`
ignores `g:` and decodes every sentence. Drive a parser with one of the
two pulls, not both.

#### Payload length policy

Each AIS message type has a layout of a floor and a ceiling in bits. By
default a payload below the floor raises `AisError`, and a payload above
the ceiling decodes with its trailing bits ignored. Pass an
`AisDecodeOptions` to change either policy:

- `ShortPayload.Pad(max_bits)` appends zero bits to a payload that is at
  most `max_bits` short of its floor, and decodes it. Use `6` for a
  sentence that lost its last armor character.
- `LongPayload.REJECT` raises `AisError` for a payload above its ceiling.

`msg.corrections` is a tuple of the `AisCorrection` values the decoder
made, under every policy. It is empty when the payload decoded as
received:

```python
from marlin.ais import AisCorrection, AisDecodeOptions, AisParser, ShortPayload

options = AisDecodeOptions(short_payload=ShortPayload.Pad(6))
parser = AisParser.streaming(options=options)
...
for correction in msg.corrections:
    match correction:
        case AisCorrection.PaddedShort(floor_bits, total_bits):
            print(f"padded {floor_bits - total_bits} bits")
        case AisCorrection.IgnoredTrailing(ceiling_bits, total_bits):
            print(f"ignored {total_bits - ceiling_bits} trailing bits")
```

A payload that the policy fails raises `AisError` with the numbers as
attributes, so a handler can log or count the failure without a second
parse. `variant` names the reason for every `AisError`:

- `"payload_below_floor"` sets `msg_type`, `total_bits` and `floor_bits`.
- `"payload_above_ceiling"` sets `msg_type`, `total_bits` and
  `ceiling_bits`.
- Every other variant (`"invalid_armor_char"`, `"payload_too_short"`,
  `"reassembly_timeout"` and the rest, listed on `AisError`) sets all four
  to `None`.

Every `AisError`, `ReassemblyError` included, has all five attributes:

```python
from marlin.ais import AisError

try:
    msg = parser.next_message()
except AisError as err:
    if err.variant == "payload_below_floor":
        # "Type 18 payload has 162 bits, below the 168-bit floor"
        log.warning("short type %s: %s of %s bits",
                    err.msg_type, err.total_bits, err.floor_bits)
```

### Both at once

If your stream mixes NMEA position updates with AIVDM reports, common on
combined GPS + AIS receivers, run two parsers against the same bytes:

```python
from marlin.nmea import Nmea0183Parser
from marlin.ais import AisParser

nmea = Nmea0183Parser.streaming()
ais = AisParser.streaming()

while chunk := source.read(4096):
    nmea.feed(chunk)
    ais.feed(chunk)
    for msg in nmea:
        ...   # typed NMEA, an AIVDM sentence as Unknown
    for msg in ais:
        ...   # AIS messages, NMEA sentences skipped
```

Each parser owns its own buffer. Feeding the same bytes to both is fine.

### KLV: single-shot encode/decode

`marlin.klv` has no streaming parser — MISB ST 0601 local sets aren't
framed inside a byte stream the way NMEA/AIS sentences are, so `decode`
and `encode` work on one complete packet at a time. `decode` takes
exactly one: a buffer that holds two packets back to back, or any byte
after the end the outer length declares, raises `KlvDecodeError`. For a
buffer that holds several, see
[several packets in one buffer](#klv-several-packets-in-one-buffer)
below.

```python
from marlin.klv import St0601, decode, encode

from marlin.field import FieldState

s = St0601(timestamp_us=1_700_000_000_000_000)
s.sensor_latitude_deg = 60.1768          # a bare number is FieldState.Value
s.platform_heading_deg = 159.97
s.platform_pitch_deg = None              # None is FieldState.NotAvailable()
wire = encode(s)                          # bytes
got = decode(wire)
print(got.sensor_latitude_deg.value, got.timestamp_us)

match got.platform_roll_deg:
    case FieldState.Value(roll):
        print(f"roll {roll}°")
    case FieldState.NotAvailable():
        print("roll omitted")
    case FieldState.SenderError(code):
        print(f"roll sender error, raw code {code}")
    case FieldState.Invalid(None):
        print("roll tag had the wrong length or occurred twice; see got.unknown")
    case _:
        pass
```

`St0601` fields are properties in engineering units: set them with plain
assignment (`s.sensor_latitude_deg = ...`), never a `set_*` method
call — none exist. A setter takes a number, `None` or a `FieldState`.
`decode` raises `KlvDecodeError` for a fault only, a structural defect
of the packet, of four kinds: the framing, the Tag 1 checksum, a
repeated Tag 1 or Tag 2, and the mandatory Tag 2 timestamp; a field's
value never fails the set. `variant` names the fault: it is the name of
the Rust `KlvDecodeError` variant in snake case, and the `marlin.klv`
stub lists the ten on the class. A packet with several faults raises
one of them, picked by the fault order that the Rust crate states for
[`decode`](https://docs.rs/marlin-klv/latest/marlin_klv/fn.decode.html#errors).
`precision_timestamp_us` takes exactly one packet too, stops at the
first Tag 2 and checks no checksum and no repeat; the Rust crate states
[what it raises for](https://docs.rs/marlin-klv/latest/marlin_klv/fn.precision_timestamp_us.html#errors).
`encode` raises `KlvEncodeError` for a value outside its tag's range or
NaN (nothing is pulled into range) and for a state the wire cannot
carry, such as `FieldState.AtLeast`.

### KLV: several packets in one buffer

A PES payload or a file of recorded metadata holds several packets back
to back. `packets` splits such a buffer before `decode`. It reads the
key and the outer length of each packet and no item, so it yields every
packet whatever its key, and a packet that `decode` refuses does not
lose the ones after it.

```python
from marlin.klv import UAS_LS_KEY, KlvDecodeError, decode, packets

with open("metadata.klv", "rb") as f:
    data = f.read()

for packet in packets(data):
    if packet.key != UAS_LS_KEY:
        continue                          # a packet of another set
    try:
        s = decode(packet.bytes)
    except KlvDecodeError as e:
        print(f"packet at offset {packet.offset}: {e}")
        continue
    print(s.timestamp_us)
```

A `Packet` has `key`, `value`, `bytes` (the whole packet, which is what
`decode` takes) and `offset` (where it starts in the buffer). An offset
in the message of a `KlvDecodeError` counts from the start of the
packet.

Iteration is lenient by default, as for the parsers: bytes that cannot
be framed as a packet are skipped, a packet cut short at the end of the
buffer included. `packets(data, strict=True)` raises `KlvSplitError` at
them instead, with `variant` (`"not_a_key"`, `"truncated"` or
`"length_overflow"`), `offset` and `count`, and calling `next()` on the
iterator again resumes after them. The Rust crate states
[where each skipped span starts and ends](https://docs.rs/marlin-klv/latest/marlin_klv/fn.packets.html).

To read a stream in chunks, iterate strictly, stop at the first
`"truncated"` and carry its bytes over to the next chunk. The packet
there may only be cut short, and what iterating on finds after its key
may be bytes of its value: an ST 0601 set can hold a 16-byte key inside
the security set of Tag 48, and a universal set holds one for each of
its items.

```python
from marlin.klv import KlvSplitError, packets

LARGEST_PACKET = 1 << 20                  # more than any packet you expect


def split_and_carry(data: bytes) -> bytes:
    """Handle the packets of `data` and return the bytes to carry over."""
    walk = packets(data, strict=True)
    while True:
        try:
            handle(next(walk))
        except StopIteration:
            return b""
        except KlvSplitError as e:
            if e.variant == "truncated":
                return data[e.offset :]


carried = b""
while chunk := f.read(65536):
    carried = split_and_carry(carried + chunk)
    while len(carried) > LARGEST_PACKET:
        carried = split_and_carry(carried[4:])
```

The inner loop is for a key whose outer length is wrong and runs past
the chunk: it is carried like a cut packet and no chunk completes it, so
once the carried bytes outgrow the largest packet you expect, drop the
first four and go on. The carried bytes are scanned again with each
chunk, so read chunks no smaller than a packet.

---

## 4. Context managers

Every parser supports the `with` protocol:

```python
from marlin.envelope import StreamingParser

with StreamingParser() as parser:
    parser.feed(chunk)
    for sentence in parser:
        handle(sentence)
```

Today this is stylistic. The parsers hold no OS resources, so explicit
scoping does nothing concrete that a plain assignment doesn't. The
value is forward compatibility: if a future parser variant ever owns a
worker thread or a socket, it cleans up via `__exit__` without breaking
existing call sites.

`OneShotParser`, `StreamingParser`, `Nmea0183Parser`, and `AisParser`
all implement the protocol.

---

## 5. Serialisation with dataclass mirrors

`marlin.dataclasses` provides a frozen `@dataclass` mirror for every
typed runtime message. Convert any message with `to_dataclass`:

```python
import dataclasses
import json

from marlin.envelope import StreamingParser
from marlin.dataclasses import to_dataclass

parser = StreamingParser()
parser.feed(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n")

for sentence in parser:
    dc = to_dataclass(sentence)
    payload = dataclasses.asdict(dc)
    print(json.dumps(payload, default=_default))
```

Coverage:

- envelope: `RawSentence`, and `TagBlock` for each TAG block of its
  `tag_blocks`, which the mirror holds as a tuple
- typed NMEA: `Gga`, `Gll`, `Hdg`, `Hdt`, `Rmc`, `Tll`, `Ttm`, `Vtg`,
  `Psxn`, `Prdid`, `Unknown`
- typed AIS bodies: `PositionReportA`, `StaticAndVoyageA`,
  `SarAircraftPositionReport`, `PositionReportB`,
  `ExtendedPositionReportB`, `AidToNavigationReport`, `StaticDataB24A`,
  `StaticDataB24B`, `BaseStationReport`, `LongRangePositionReport`,
  `Other`
- AIS wrapper: `AisMessage`
- field states: `Value`, `AtLeast`, `NotAvailable`, `SenderError` and
  `Invalid`, generic frozen dataclasses with a `kind` literal, which a
  message mirror holds in its field for each property that is a field
  state; the AIS sum types `RateOfTurn`, `Timestamp` and `Type24BExtent`
  as variant mirrors under a namespace class of the type's name

A few mirrors carry `bytes` fields: `RawSentence.fields`,
`TagBlock.content`, `Psxn.token`, `PrdidRaw.fields`,
`Other.raw_payload`. `json.dumps` rejects raw bytes, so pass a
`default=` handler:

```python
def _default(value):
    return value.hex() if isinstance(value, bytes) else str(value)
```

A field state serialises as a dict with its `kind` and payload:
`{"speed_kn": {"kind": "value", "value": 22.4}}`,
`{"speed_over_ground_kn": {"kind": "at_least", "bound": 102.2}}`,
`{"hdop": {"kind": "not_available"}}`. An enum payload (`fix_quality`,
`navigation_status`, `epfd`, etc.) is stored as its wire integer, which
JSON encodes without help. The dict form is the one to `match` on
after a round trip through JSON:

```python
for name, state in payload.items():
    match state:
        case {"kind": "value", "value": value}:
            print(f"{name} = {value}")
        case {"kind": "at_least", "bound": bound}:
            print(f"{name} >= {bound}")
        case {"kind": "not_available"}:
            pass
        case {"kind": "sender_error" | "invalid", "code": code}:
            print(f"{name} unusable ({code})")
        case _:
            pass  # a plain value such as `talker` or `mmsi`
```

The mirrors plug into `msgspec`, `pydantic` adapters, structured
loggers, or anything else that reads plain Python dataclasses.

A message compares and hashes by what it holds, as its dataclass mirror
does: two messages of one class are equal when every property is, and a
`set` holds equal messages once. So a test can build the message it
expects and compare,
`assert message == Hdt(talker=b"HE", heading_true_deg=12.5)`, and a
repeated report can be dropped with a `set`. A message is never equal
to its dataclass mirror; convert both or neither. `marlin.klv.St0601`
has setters, so it compares the same way and has no hash. The parsers
compare by identity.

A message is built by keyword, and so is its dataclass mirror: a
positional argument raises `TypeError`. A later version can add a field
to a message where the wire has it, between two others, and a call by
keyword does not move. For the same reason a class pattern names what
it reads, `case Hdt(talker=b"HE", heading_true_deg=heading)`, and code
reads a field of a mirror by name, never by its place in
`dataclasses.fields()` or `dataclasses.astuple()`. A class that cannot
gain a field takes its arguments in position: a value type such as
`UtcTime(9, 27, 50, 0)`, `ShipType(37)` and a variant class such as
`FieldState.Value(12.5)`. See
[ADR-0030](../../docs/adr/0030-a-binding-class-that-can-grow-takes-its-fields-by-keyword.md).

`repr()` of a message prints every property under the property's own
name: `Hdt(talker=b'HE', heading_true_deg=FieldState.Value(12.5))`.
The text is for a person to read, in a log or a debugger, and may
change in any release. Code reads the properties, or a mirror. The
classes that hold bytes or lines as sent (`RawSentence`, `TagBlock`,
`TagBlocks`, `TagBlockGroup`, `DiscardedGroup`, `marlin.klv.Packet`)
print a summary:
`RawSentence(talker=b'GP', sentence_type='GGA', 14 fields, checksum_ok=True)`.

---

## Where to go next

- `examples/` has six runnable scripts: file replay, single datagrams,
  TCP-style framing, AIS reassembly, a stdin pipeline, and a live ship
  tracker (envelope + AIS combined).
- `README.md` covers install, the error hierarchy, and AIS timeouts and
  clock modes.
- `CHANGELOG.md` tracks per-version changes.
- `python/marlin/*/__init__.pyi` has exact type signatures for every
  public symbol.
