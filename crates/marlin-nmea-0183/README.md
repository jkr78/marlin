# marlin-nmea-0183

Typed decoders for NMEA 0183 sentences. Built on top of
[`marlin-nmea-envelope`](../marlin-nmea-envelope).

## Supported sentences

| Type | Status | Notes |
| --- | --- | --- |
| `$__GGA` | ✅ done | Global Positioning System Fix Data; the station ID is an optional trailing field |
| `$__GLL` | ✅ done | Geographic Position, Latitude/Longitude (NMEA 2.3+ mode) |
| `$__HDG` | ✅ done | Heading, Deviation and Variation; the two corrections decode to signed degrees (`E` positive, `W` negative) |
| `$__HDT` | ✅ done | True Heading |
| `$__RMC` | ✅ done | Recommended Minimum Specific GNSS Data; pre-2.3 (11 fields), 2.3+ with mode (12 fields), and 4.10+ with nav status (13 fields) all accepted |
| `$__TLL` | ✅ done | Target Latitude/Longitude (radar/ARPA); name, UTC time, status and reference flag are optional trailing fields |
| `$__TTM` | ✅ done | Tracked Target Message (radar/ARPA); the NMEA 3.0 UTC time and acquisition type fields are optional |
| `$__VTG` | ✅ done | Course Over Ground / Ground Speed (NMEA 2.3+ mode) |
| `$PSXN` | ✅ done | Proprietary motion sentence; 6 data fields whose meaning is install-configured via [`PsxnLayout`]. Default `rphx` (roll, pitch, heave, ignored ×3). Supports TSS sine-encoded variants. |
| `$PRDID` | ✅ done | Proprietary attitude; two dialects (`PitchRollHeading`, `RollPitchHeading`). Default dialect is `Unknown` → preserves raw fields. Select via [`DecodeOptions::with_prdid_dialect`]. |

(`__` is the 2-byte talker — `GP`, `IN`, `GN`, etc. The decoder
doesn't dispatch on talker; it's preserved as metadata.)

## Quickstart

```rust
use marlin_nmea_0183::{Nmea0183Message, Nmea0183Parser, Streaming};

let mut parser = Nmea0183Parser::new(Streaming::new());
parser.feed(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n");

while let Some(result) = parser.next_message() {
    match result {
        Ok(Nmea0183Message::Gga(gga)) => {
            println!("fix at {:?}, {:?}", gga.latitude_deg, gga.longitude_deg);
        }
        Ok(_) => {}
        Err(err) => eprintln!("skipped: {err}"),
    }
}
```

`Streaming` is the source mode for byte streams (TCP, serial).
`OneShot` is the one-shot source mode, for framed transports such as UDP
datagrams: one sentence per frame, with or without a trailing `\r\n`. A
frame is the bytes fed before a pull. To pick the source mode at runtime,
wrap `Parser`, the envelope's mode enum, which this crate re-exports.
`with_options` configures the strict-by-default decoding of the
proprietary sentences (PSXN layout, PRDID dialect):

```rust
use marlin_nmea_0183::{DecodeOptions, Nmea0183Parser, Parser, PrdidDialect};

let source = if transport_is_udp {
    Parser::one_shot()
} else {
    Parser::streaming()
};
let options = DecodeOptions::default()
    .with_prdid_dialect(PrdidDialect::PitchRollHeading);
let mut parser = Nmea0183Parser::with_options(source, options);
```

By default a source requires a checksum on every sentence. For a
device that sends none, build the source with
`with_checksum_policy(ChecksumPolicy::Optional)`; `ChecksumPolicy` is
re-exported too. The checksum policy is the source's: this crate has
none of its own, and a typed message does not say whether its sentence
had a checksum. `Nmea0183Message::Unknown` hands back the
`RawSentence`, whose `checksum_ok` says it.

## What this crate adds over the envelope

- **Typed structs** (`GgaData`, `VtgData`, …) whose fields are
  `FieldState<T>`: an empty field is `NotAvailable`, text the decoder
  cannot read is `Invalid`, and `value()` reads a field as an
  `Option<T>`. A field's value never fails the sentence; `decode`
  fails only with `Nmea0183DecodeError::NotEnoughFields`, for a
  sentence below its decoder's floor.
- **Coordinate conversion**: NMEA's `ddmm[.mm]` and `dddmm[.mm]` forms
  → signed decimal degrees, with hemisphere characters folded in. Only
  those forms are read: text with another count of digits before the
  decimal point, a sign, or minutes of 60 or more is an invalid field.
- **Strict dispatch**: unknown sentence types return
  `Nmea0183Message::Unknown(RawSentence)` so callers can decide whether
  to log, ignore, or decode further — the raw bytes are preserved.

## Extension points

Each sentence type has a **public** `decode_<type>` function
(`decode_gga`, `decode_hdt`, …). Downstream crates that need to handle
proprietary sentences not in this crate can build their own message
enum and delegate to our decoders for the standard types:

```rust
use marlin_nmea_envelope::RawSentence;
use marlin_nmea_0183::{decode_gga, decode_hdt, GgaData, HdtData};

pub enum MyMsg<'a> {
    Gga(GgaData),
    Hdt(HdtData),
    MyProprietary(/* ... */),
    Unknown(RawSentence<'a>),
}

pub fn decode<'a>(raw: &RawSentence<'a>) -> MyMsg<'a> {
    match raw.sentence_type {
        "GGA"   => decode_gga(raw).map(MyMsg::Gga).unwrap_or(MyMsg::Unknown(raw.clone())),
        "HDT"   => decode_hdt(raw).map(MyMsg::Hdt).unwrap_or(MyMsg::Unknown(raw.clone())),
        "MYPRO" => { /* downstream logic */ MyMsg::MyProprietary(...) }
        _       => MyMsg::Unknown(raw.clone()),
    }
}
```

Zero-cost: the dispatcher is just a `match`, the decoders are plain
functions, and no trait objects or runtime registries are involved.

A sentence decoder takes a sentence of its own sentence type and no
other: `decode_hdt` on a GGA sentence returns
`Nmea0183DecodeError::WrongSentenceType`, so a dispatcher that matches
one type and calls the decoder of another fails at once. To decode a
sentence that carries a standard layout under another address, clone
it and set `sentence_type` on the clone to the type the decoder takes.

## MSRV

1.82.

## License

Dual-licensed under MIT OR Apache-2.0.
