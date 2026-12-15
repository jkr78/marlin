# marlin-nmea-envelope

Sans-I/O NMEA 0183 envelope parser. Foundation crate of the `marlin` suite.

## What this crate does

- Locates NMEA 0183 sentence boundaries in a byte feed
- Verifies the XOR checksum (bytes between `$`/`!` and `*`), and for a
  device that sends none, yields a sentence with no checksum when the
  source is built with `ChecksumPolicy::Optional`
- Splits the payload into fields (empty fields preserved as empty slices)
- Recognizes NMEA 4.10 TAG blocks (`\...*hh\`): every TAG block
  before a sentence, with its content, whether its checksum matched,
  and the `s:` and `c:` fields on request
- Yields TAG blocks that have no sentence after them, through
  `next_line` and `parse_line`
- Assembles TAG block groups, the lines a `g:` field links, with
  `TagBlockGroupAssembler`: a group is returned whole, and reads the
  `s:` and `c:` that were sent on one line of it
- Exposes two sentence sources, each fed and pulled with methods of its
  own, `feed` and `next_sentence`:
  - [`OneShot`] — one frame at a time, each holding one sentence (for
    single-sentence UDP datagrams)
  - [`Streaming`] — buffered scanning for TCP-style byte streams, and
    for datagrams that carry several sentences
- Plus the [`SentenceSource`] trait both implement, for code that is
  generic over the source, and the [`LineSource`] trait for generic
  code that pulls lines
- Plus a [`Parser`] enum, itself a `SentenceSource` and a `LineSource`,
  for choosing the source mode at runtime with zero-cost static dispatch

## What this crate does not do

- **No I/O.** The caller drives bytes in and parsed sentences out.
- **No typed decoding** of specific sentence types. That is the job of
  `marlin-nmea-0183` and `marlin-ais`.

## Quickstart

### One-shot (one sentence per frame, no terminator required)

```rust
use marlin_nmea_envelope::OneShot;

let mut parser = OneShot::new();
parser.feed(b"$GPGGA,123519*77"); // checksum 0x77 = XOR of "GPGGA,123519"
let sentence = parser.next_sentence().unwrap().unwrap();
assert_eq!(sentence.sentence_type, "GGA");
assert!(sentence.checksum_ok);
```

### Streaming (multiple sentences per feed, terminators consumed)

```rust
use marlin_nmea_envelope::Streaming;

let mut parser = Streaming::new();
parser.feed(b"$GPGGA,123519*77\r\n$GPGGA,123519*77\r\n");
while let Some(result) = parser.next_sentence() {
    let sentence = result.expect("parse error");
    // ...
}
```

### A device that sends no checksum

A source requires a checksum on every sentence: that is its default
checksum policy, `ChecksumPolicy::Required`. Built with
`ChecksumPolicy::Optional`, it yields a sentence that has none, with
`checksum_ok` false. A checksum that is there must match all the same.

```rust
use marlin_nmea_envelope::{ChecksumPolicy, Streaming};

let mut parser = Streaming::new().with_checksum_policy(ChecksumPolicy::Optional);
parser.feed(b"$GPGGA,123519\r\n$GPGGA,123519*77\r\n");

assert!(!parser.next_sentence().unwrap().unwrap().checksum_ok);
assert!(parser.next_sentence().unwrap().unwrap().checksum_ok);
```

A sentence with no checksum ends at a line end, or in one-shot at the
end of the frame; the docs of `ChecksumPolicy::Optional` say what
follows from that. `OneShot` and `Parser` take the policy the same
way; `parse` and `parse_line` take none.

### Source mode chosen at runtime (config-driven)

```rust
use marlin_nmea_envelope::Parser;

let mut parser = if transport_is_udp {
    Parser::one_shot()
} else {
    Parser::streaming()
};
// Identical call shape for both modes.
parser.feed(&bytes);
while let Some(Ok(s)) = parser.next_sentence() { ... }
```

`Parser` is a `SentenceSource`, so the typed parsers in
`marlin-nmea-0183` and `marlin-ais` wrap it exactly as they wrap
`OneShot` or `Streaming`.

## Features

| Flag | Default | Purpose |
| --- | --- | --- |
| `tracing` | off | Emits `tracing` events for discarded garbage, skipped TAG blocks, cleared bytes, lines past the maximum line length, and TAG block checksum mismatches. Add a subscriber in the host application to see them. |

## Architectural commitments

- **Sans-I/O** — no sockets, no runtime, no file handles.
- **One parser core** shared by both modes.
- **`complete` nom parsers** only — no `Err::Incomplete` propagation.
- **Zero-copy** borrows: a `RawSentence` borrows its bytes from the
  source's internal buffer, or from the slice given to `parse`. The list
  of its fields is a `Vec`, allocated for each sentence that has fields.
- **TAG block checksum mismatches are advisory**, not fatal (ADR-0006).
- **Panic-free** on all inputs; verified by cargo-fuzz.

## Minimum Supported Rust Version

1.82

## License

Licensed under either of Apache License 2.0 or MIT License at your option.

[`SentenceSource`]: https://docs.rs/marlin-nmea-envelope/latest/marlin_nmea_envelope/trait.SentenceSource.html
[`LineSource`]: https://docs.rs/marlin-nmea-envelope/latest/marlin_nmea_envelope/trait.LineSource.html
[`OneShot`]: https://docs.rs/marlin-nmea-envelope/latest/marlin_nmea_envelope/struct.OneShot.html
[`Streaming`]: https://docs.rs/marlin-nmea-envelope/latest/marlin_nmea_envelope/struct.Streaming.html
[`Parser`]: https://docs.rs/marlin-nmea-envelope/latest/marlin_nmea_envelope/enum.Parser.html
