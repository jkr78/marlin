# marlin-py

Python bindings for the Marlin Rust suite — NMEA 0183 envelope parsing,
typed sentence decoding, AIS (AIVDM/AIVDO) message decoding with
multi-sentence reassembly, and MISB ST 0601 (KLV) encode/decode.

## Status

Wraps five Rust crates: `marlin-nmea-envelope` (framing + checksum),
`marlin-nmea-0183` (GGA, GLL, HDG, HDT, RMC, TLL, TTM, VTG, PSXN, PRDID
typed decoders), `marlin-ais` (Types 1/2/3/5/9/18/19/21/24A/24B +
reassembly), `marlin-klv` (MISB ST 0601 UAS Datalink Local Set
encode/decode), and `marlin-field` (`FieldState`, the decoded-field
state every decoded field reads, in `marlin.field`). `py.typed` marker
and `.pyi` stubs ship with the package; mypy `--strict` is clean across
the entire `python/marlin/`, `tests/`, and `examples/` tree.

## Install

The PyPI distribution name is `marlin-py`; the Python import name stays
plain `marlin`.

```bash
# From PyPI — wheels for Linux x86_64 / aarch64, macOS universal2,
# Windows x86_64. abi3 wheel covers Python 3.10 through 3.15+.
pip install marlin-py

# Local development — build the extension in-place
cd bindings/python
maturin develop
```

## Quickstart: envelope

```python
from marlin.envelope import StreamingParser

parser = StreamingParser()
parser.feed(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n")
for sentence in parser:
    talker = sentence.talker.decode() if sentence.talker else ""
    print(talker, sentence.sentence_type, sentence.checksum_ok)
    # GP GGA True
```

`OneShotParser` handles UDP datagrams that carry one sentence each (no
`\r\n` required); for datagrams with several, feed a `StreamingParser`
and `clear()` it after each. `parse()` is a
one-call convenience for a single complete sentence.

A sentence has every NMEA 4.10 TAG block that stood before it as
`sentence.tag_blocks`, with `source` and `unix_time` for the `s:` and
`c:` fields. TAG blocks sent with no sentence after them are yielded by
`parser.lines()`; the guide has both.

## Quickstart: NMEA typed decode

```python
from marlin.envelope import parse
from marlin.nmea import Nmea0183Parser, decode_gga, DecodeOptions, PrdidDialect

# Single-sentence convenience.
raw = parse(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47")  # raises EnvelopeError on framing/checksum failure
gga = decode_gga(raw)                # raises Nmea0183DecodeError for a sentence that is not GGA, or has too few fields
print(gga.latitude_deg.value, gga.longitude_deg.value, gga.fix_quality.value)

# Streaming parser — same feed/iterate API as the envelope layer.
parser = Nmea0183Parser.streaming()
parser.feed(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n")
for msg in parser:
    print(type(msg).__name__, msg)
```

Every decoded field of a message is a `marlin.field.FieldState`: `.value`
is `None` unless the field holds a value, and a `match` on the variant
class tells not available from invalid (see `GUIDE.md` §3). A field state
is always truthy, so test `.value`, never the object.

`DecodeOptions` configures dialect-sensitive sentences:

```python
opts = DecodeOptions().with_prdid_dialect(PrdidDialect.PITCH_ROLL_HEADING)
parser = Nmea0183Parser.streaming(options=opts)
```

Per-sentence extension functions (`decode_gga`, `decode_gll`, `decode_hdg`,
`decode_hdt`, `decode_rmc`, `decode_tll`, `decode_ttm`, `decode_vtg`,
`decode_psxn`, `decode_prdid`) are public so downstream code can build its
own message enum and delegate to Marlin for the standard types.

## Quickstart: AIS

```python
from marlin.ais import AisParser, PositionReportA

parser = AisParser.streaming()
parser.feed(b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23\r\n")
for msg in parser:
    if isinstance(msg.body, PositionReportA):
        print(msg.body.mmsi, msg.body.latitude_deg.value, msg.body.longitude_deg.value)
```

A message that the bindings do not decode arrives with an `Other` body,
which keeps its payload; the
[guide](GUIDE.md#ais-only-typed-aismessage) shows how to read it with
`BitReader`.

Multi-sentence reassembly is automatic — feed fragments in order and the
parser yields a complete `AisMessage` only when the last fragment arrives.
Give one parser the sentences of one receiver. Each receiver numbers its
multi-sentence messages on its own, so when a feed interleaves the
fragments of two receivers the parser can complete a message from
fragments of both.

A payload below its type's floor raises `AisError` by default, with
`variant` `"payload_below_floor"` and the numbers in `msg_type`,
`total_bits` and `floor_bits`. Pass
`options=AisDecodeOptions(short_payload=ShortPayload.Pad(6))` to decode a
payload that lost its last armor character, or
`AisDecodeOptions(long_payload=LongPayload.REJECT)` to fail a payload above
its type's ceiling. `msg.corrections` reports each change the decoder made
to the payload length. See [`GUIDE.md`](./GUIDE.md).

## Quickstart: KLV

```python
from marlin.klv import St0601, decode, encode

s = St0601(timestamp_us=1_700_000_000_000_000)
s.sensor_latitude_deg = 60.1768          # a bare number is FieldState.Value
s.platform_heading_deg = 159.97
wire = encode(s)                          # bytes; KlvEncodeError if out of range
got = decode(wire)
print(got.sensor_latitude_deg.value, got.timestamp_us)
```

`St0601` fields are properties in engineering units, not setter methods:
assign `s.sensor_latitude_deg = ...` (a number, `None` for not
available, or a `FieldState`). `decode` raises `KlvDecodeError` for a
fault only, a structural defect of the packet (in the framing, the
Tag 1 checksum, a repeated Tag 1 or Tag 2, or the mandatory Tag 2
timestamp); a field's value never fails the set. `decode`
takes exactly one packet. `encode` raises
`KlvEncodeError` for a value outside its tag's range or a field state
the wire cannot carry.
`precision_timestamp_us(data)` reads Tag 2 alone, without verifying the
checksum, for callers that only need a cheap timestamp peek; it takes
exactly one packet too.

A PES payload or a file of recorded metadata holds several packets back
to back. `packets(data)` splits it, and yields a `Packet` of any key:

```python
from marlin.klv import UAS_LS_KEY, decode, packets

for packet in packets(data):
    if packet.key == UAS_LS_KEY:
        print(decode(packet.bytes).timestamp_us)
```

Bytes that cannot be framed as a packet are skipped;
`packets(data, strict=True)` raises `KlvSplitError` at them.

## AIS timeouts and clock modes

Fragment reassembly has three timeout behaviours, selected at construction.

**No timeout** — a partial is held until it completes or is discarded.
With 16 partials open, the next one evicts the oldest. No clock reads
occur:

```python
parser = AisParser.streaming()          # timeout_ms omitted → no timeout
```

**Auto clock** — the binding calls `time.monotonic_ns()` internally to
drive the timeout. Use this when system time is reliable and you do not
need deterministic replay:

```python
parser = AisParser.streaming(timeout_ms=60_000)          # clock="auto" implied
# or explicitly:
parser = AisParser.streaming(timeout_ms=60_000, clock="auto")
```

**Manual clock** — the caller drives the clock via `tick(now_ms=...)`. No
clock reads occur inside the binding. This is the correct mode for unit
tests, simulators, and any environment where `time` is patched:

```python
parser = AisParser.streaming(timeout_ms=60_000, clock="manual")

parser.feed(fragment_bytes)
parser.tick(now_ms=current_time_ms)     # time out stale partials at this instant
for msg in parser:
    ...
```

Calling `tick()` on a parser that wasn't built with `clock="manual"` raises
`ValueError` — including parsers built with no `timeout_ms` (which default to
`clock="auto"`).

## AIS messages with their TAG blocks

A feed that puts an NMEA 4.10 TAG block before its sentences says there
which receiver heard a message (`s:`) and when (`c:`). `tagged()` and
`next_tagged_message()` take the place of `for msg in parser` and
`next_message()`, and yield each message as a `TaggedAisMessage`:

```python
parser = AisParser.streaming()

parser.feed(chunk)
for tagged in parser.tagged():
    receiver = tagged.tag_blocks.source      # the last s:, or None
    heard_at = tagged.tag_blocks.unix_time   # the last c:, or None
    message = tagged.message                 # the AisMessage
```

The tagged pull also assembles TAG block groups, the lines a `g:` field
links, so a message comes with the TAG blocks of its whole group. Open
groups have limits and an age limit of their own, the keyword arguments
`max_open_groups`, `max_group_lines` and `group_timeout_ms`; the clock
that serves `timeout_ms` serves `group_timeout_ms` too. Drive a parser
with one of the two pulls, not both. The
[guide](GUIDE.md#ais-only-typed-aismessage) has the errors a group adds.

## Errors

The exceptions marlin defines are `MarlinError` subclasses.
`MarlinError` is importable from `marlin`, and each of the others from
the submodule of its name: `marlin.envelope`, `marlin.nmea`
(`Nmea0183DecodeError`), `marlin.ais` (`ReassemblyError`,
`PartialDiscardedError` and `GroupDiscardedError` too) and
`marlin.klv`:

- `EnvelopeError` — framing or checksum failure
- `EnvelopeGroupError` — a line that cannot join the TAG block group
  its `g:` field claims, from `TagBlockGroupAssembler.feed`,
  `grouping()`, `AisParser.next_tagged_message()` or
  `AisParser.tagged(strict=True)`
- `Nmea0183DecodeError` — a typed NMEA sentence with fewer fields than
  its decoder's floor, or one of another sentence type given to a
  sentence decoder such as `decode_gga`; a bad field is a field state,
  never an error
- `AisError` — a sentence that is not an AIS sentence, malformed fields
  around its payload, a bad armor character or fill-bits count, or a
  payload length outside its message type's layout; an envelope failure
  too, with the `EnvelopeError` as its cause. `variant` names the reason,
  and a length failure also carries `msg_type`, `total_bits` and
  `floor_bits` or `ceiling_bits`
- `ReassemblyError` — a fragment out of order; the base class of
  `PartialDiscardedError` too, so catching it catches both
- `PartialDiscardedError` (a `ReassemblyError`) — a partial the
  reassembler discarded (replaced, timed out, evicted, or broken by a
  fragment out of order); `partial` is the discard record, with the
  cause and how many fragments the partial held
- `GroupDiscardedError` — an open TAG block group that an `AisParser`
  discarded, none of whose lines was decoded, from
  `next_tagged_message()` or `tagged(strict=True)`; `group` is the
  discard record, with the cause and the lines
- `KlvError` — the base class of the KLV errors below; the bindings
  raise one of those, never `KlvError` itself
- `KlvDecodeError` (a `KlvError`) — a KLV decode failed for a fault, a
  structural defect of the packet (in the framing, the Tag 1 checksum,
  a repeated Tag 1 or Tag 2, or the mandatory Tag 2 timestamp);
  `variant` names the fault, and a packet with several raises one,
  picked by the
  [fault order of `decode`](https://docs.rs/marlin-klv/latest/marlin_klv/fn.decode.html#errors)
- `KlvEncodeError` (a `KlvError`) — a KLV encode failed: a value outside
  its tag's range or NaN, or a field state the wire cannot carry;
  carries `variant`, `tag` and `kind`
- `KlvSplitError` (a `KlvError`) — bytes of a buffer that
  `marlin.klv.packets` could not frame as a packet, raised by strict
  iteration only; carries `variant`, `offset` and `count`

Iterating a parser (`for msg in parser`) is lenient iteration: it skips
a `MarlinError` and raises any other exception.
`parser.iter(strict=True)` is strict iteration and raises the
`MarlinError` too.

A parser requires a checksum on every sentence: that is its default
checksum policy. For a device that sends none, build the parser with
`checksum=ChecksumPolicy.OPTIONAL` (`marlin.envelope.ChecksumPolicy`): a
sentence with no checksum is then yielded, with `checksum_ok` `False`. A
checksum that is there must match under either checksum policy. The
guide says where such a sentence ends.

A `RuntimeError` that names an unsupported variant reports a bug in the
bindings, never bad input: the Rust crates produced a variant these
bindings have no member for. It is not a `MarlinError`, so lenient
iteration raises it. Please report it.

Property tests (via Hypothesis) verify panic-freedom on arbitrary byte
inputs — no input can cause the binding to crash the interpreter.

## Examples

Six runnable scripts live in `bindings/python/examples/`:

| Script | What it shows |
| --- | --- |
| `one_shot_no_crlf.py` | Single-datagram framing without `\r\n` (`OneShotParser`) |
| `parse_log_file.py` | Disk-backed `.nmea` log replay (`StreamingParser`) |
| `streaming_tcp_style.py` | TCP-style chunked feed; sentences straddle `feed()` boundaries |
| `decode_aivdm_log.py` | Multi-fragment AIS reassembly: Type 1 + Type 5 |
| `parse_stdin.py` | Stdin pipe reader for live NMEA/AIS capture |
| `live_ais_dashboard.py` | Live ship tracker: envelope + AIS in one script, periodic refresh |

## Type stubs

The `py.typed` marker is included in the package. Every public class,
function, and constant has a `.pyi` stub. Downstream projects that run
`mypy --strict` get full type-check coverage without extra configuration.

## Rust crates

The Python bindings wrap five Rust crates:
[`marlin-nmea-envelope`](../../crates/marlin-nmea-envelope),
[`marlin-nmea-0183`](../../crates/marlin-nmea-0183),
[`marlin-ais`](../../crates/marlin-ais),
[`marlin-klv`](../../crates/marlin-klv),
[`marlin-field`](../../crates/marlin-field).

## MSRV / Python version

Rust 1.85 to build from source. Python 3.10+.

## License

Dual-licensed under MIT OR Apache-2.0.
