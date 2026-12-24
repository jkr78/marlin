# marlin-ais

Sans-I/O typed decoders for AIS (AIVDM/AIVDO) messages. Built on top of
[`marlin-nmea-envelope`](../marlin-nmea-envelope).

## Supported message types

| Type | Struct | Fields |
| --- | --- | --- |
| 1, 2, 3 | `PositionReportA` | Class A position report: navigation status, rate of turn, SOG, position, COG, true heading, manoeuvre indicator, transmit power |
| 4, 11 | `BaseStationReport` | Base station report and UTC/date response: UTC date and time, position, EPFD, RAIM |
| 5 | `StaticAndVoyageA` | Class A static and voyage data: IMO number, call sign, name, ship type, dimensions, EPFD, ETA, draught, destination |
| 9 | `SarAircraftPositionReport` | SAR aircraft position report: altitude, SOG in whole knots, position, COG, altitude sensor |
| 18 | `PositionReportB` | Class B position report: SOG, position, COG, true heading, transmit power, Class B capability flags |
| 19 | `ExtendedPositionReportB` | Class B extended position report: the Type 18 position fields plus name, ship type, dimensions, EPFD |
| 21 | `AidToNavigationReport` | Aid-to-navigation report: AtoN type, name with its optional extension, label, position, dimensions, EPFD, off-position and virtual flags |
| 24 Part A | `StaticDataB24A` | Class B static data: vessel name |
| 24 Part B | `StaticDataB24B` | Class B static data: ship type, vendor ID and manufacturer ID (two readings of one field), call sign, EPFD, VDES capabilities, and dimensions or the mother-ship MMSI of an auxiliary craft |
| 27 | `LongRangePositionReport` | Satellite position report: navigation status, position in 1/10 minute, SOG and COG in whole units, position latency |

Every other message type decodes to `AisMessageBody::Other`, which
keeps the message type and the raw bit buffer so you can run your own
decoder with `BitReader`.

Field layouts follow ITU-R M.1371-6 Annex 7. Every field the wire can
put in a non-value state is a `FieldState<T>`: a not-available code is
`NotAvailable`, an over-range code is `AtLeast(bound)` with the bound
in engineering units (102.2 kn, 4094 m), and a code the standard leaves
undefined is `Invalid` with the raw code. `value()` reads a field as an
`Option<T>`. A field's value never fails the message; a decode fails
only for framing, the wrapper, the armor, a payload below the type's
floor or reassembly.

Each typed message type has a layout of `floor..=ceiling` bits. By
default a payload below the floor fails, and a payload above the ceiling
decodes with its trailing bits ignored. `AisDecodeOptions` can pad a
payload that is a few bits short with zeros (`ShortPayload::Pad`) or fail
a long one (`LongPayload::Reject`). A payload that fails names its
message type and both lengths in
`AisError::PayloadBelowFloor { msg_type, floor_bits, total_bits }` or
`AisError::PayloadAboveCeiling { msg_type, ceiling_bits, total_bits }`.
`AisMessage::corrections` reports each change the decoder made to the
payload length, under every policy:

```rust
use marlin_ais::{AisCorrection, AisDecodeOptions, AisFragmentParser, OneShot, ShortPayload};

let options = AisDecodeOptions::default()
    .with_short_payload(ShortPayload::Pad { max_bits: 6 });
let mut parser = AisFragmentParser::with_options(OneShot::new(), options);
parser.feed(b"!AIVDM,1,1,,A,B3u?640000CVgO8l;8Md6GqUoP0,0*06");
let msg = parser.next_message().unwrap().unwrap();
assert_eq!(
    msg.corrections,
    [AisCorrection::PaddedShort { floor_bits: 168, total_bits: 162 }],
);
```

`AisFragmentParser` takes bytes and yields `AisMessage` values. It
reassembles multi-sentence messages keyed on `(channel,
sequential_id)`, evicts the oldest partial once 16 are open, and can
time partials out by age when you supply a clock. Every partial it
discards comes back as an `AisError::ReassemblyDiscarded` record with
the cause and the fragments the partial held. Give one parser the
sentences of one receiver: each receiver assigns its own sequential
ids, so a feed that interleaves the fragments of two receivers can put
two messages on one key, and the parser can then complete a message
from fragments of both.

## Quickstart

```rust
use marlin_ais::{AisFragmentParser, AisMessageBody, Streaming};

let mut parser = AisFragmentParser::new(Streaming::new());
parser.feed(b"!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23\r\n");

while let Some(result) = parser.next_message() {
    match result {
        Ok(msg) => {
            if let AisMessageBody::Type1(report) = msg.body {
                let lat = report.latitude_deg.value();
                let lon = report.longitude_deg.value();
                println!("{} at {lat:?}, {lon:?}", report.mmsi);
            }
        }
        Err(err) => eprintln!("skipped: {err}"),
    }
}
```

`Streaming` is the source mode for byte streams (TCP, serial).
`OneShot` is the one-shot source mode, for framed transports such as UDP
datagrams: one sentence per frame, with or without a trailing `\r\n`. A
frame is the bytes fed before a pull. To pick the source mode at runtime,
wrap `Parser`, the envelope's mode enum, which this crate re-exports:

```rust
use marlin_ais::{AisFragmentParser, AisReassembler, Parser};

let source = if transport_is_udp {
    Parser::one_shot()
} else {
    Parser::streaming()
};
let reassembler = AisReassembler::with_timeout_ms(16, 30_000);
let mut parser = AisFragmentParser::with_reassembler(source, reassembler);
```

By default a source requires a checksum on every sentence. For a
device that sends none, build the source with
`with_checksum_policy(ChecksumPolicy::Optional)`; `ChecksumPolicy` is
re-exported too. The checksum policy is the source's: this crate has
none of its own, and a decoded message does not say whether its
sentences had a checksum.

A feed that puts an NMEA 4.10 TAG block before its sentences says
there which receiver heard a message (`s:`) and when (`c:`).
`next_tagged_message` takes the place of `next_message` and yields
each message as a tagged message, with the TAG blocks of the lines
that carried it:

```rust
use marlin_ais::{AisFragmentParser, Streaming};

let mut parser = AisFragmentParser::new(Streaming::new());
parser.feed(b"\\s:r003669959,c:1577836800*70\\!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23\r\n");

while let Some(result) = parser.next_tagged_message() {
    match result {
        Ok(tagged) => {
            let receiver = tagged.tag_blocks().source();     // Some(b"r003669959")
            let heard_at = tagged.tag_blocks().unix_time();  // Some(1_577_836_800)
            let message = tagged.message;
        }
        Err(err) => eprintln!("skipped: {err}"),
    }
}
```

A message of several sentences comes with the TAG blocks of all of
them, read as one TAG block run; `TaggedAisMessage::tag_blocks` says
how. Some feeds link lines into a TAG block group with a `g:` field and
send `s:` and `c:` on one line of it: the pull assembles the groups, so
a message comes with the TAG blocks of its whole group. It uses a group
whole or not at all, as NMEA 0183 4.10 (7.7) rules: a group that does
not complete yields `AisError::GroupDiscarded` with the lines it held,
and none of its messages. `next_message` ignores `g:` and decodes every
sentence.
Drive a parser with one of the two pulls, not both.

## What AIS is

AIS (Automatic Identification System) is a maritime collision-
avoidance protocol defined by ITU-R M.1371. Ships, base stations, and
AtoNs broadcast binary messages over VHF; receivers translate them to
`!AIVDM` / `!AIVDO` NMEA-0183-framed sentences for consumption by
backend systems. This crate decodes those sentences into typed Rust
structs.

Wire stack:

```text
binary AIS message (ITU-R M.1371)
  ↓ ASCII-armored (6 bits per character, IEC 61162-1)
!AIVDM/!AIVDO sentence (NMEA 0183)
  ↓ marlin-nmea-envelope
RawSentence
  ↓ marlin-ais (this crate)
typed AisMessage
```

## MSRV

1.82.

## License

Dual-licensed under MIT OR Apache-2.0.
