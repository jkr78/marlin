# marlin-fuzz

Fuzz targets for the marlin suite. **Requires nightly Rust.**

## Prerequisites

```sh
cargo install cargo-fuzz          # one-time
rustup toolchain install nightly  # one-time
```

## Run

```sh
# Short smoke test on a single target:
cargo +nightly fuzz run envelope       -- -max_total_time=60
cargo +nightly fuzz run ais_armor      -- -max_total_time=60
cargo +nightly fuzz run ais_bit_reader -- -max_total_time=60
cargo +nightly fuzz run ais_parser     -- -max_total_time=60
cargo +nightly fuzz run ais_reassembler -- -max_total_time=60
cargo +nightly fuzz run ais_tagged_parser -- -max_total_time=60
cargo +nightly fuzz run tag_block_groups -- -max_total_time=60
cargo +nightly fuzz run nmea_0183_decode -- -max_total_time=60
cargo +nightly fuzz run klv_decode     -- -max_total_time=60
cargo +nightly fuzz run klv_encode     -- -max_total_time=60
cargo +nightly fuzz run klv_packets    -- -max_total_time=60

# Via just:
just fuzz envelope 60
just fuzz-smoke-all            # 30 s each target
just fuzz-release              # one CPU-hour per target, before a release
```

## Targets

| Name             | Fuzzes                                                   |
| ---------------- | -------------------------------------------------------- |
| `envelope`       | `Streaming` feed, pull and `clear`; `OneShot` against `parse` |
| `ais_armor`      | `armor::decode(payload, fill_bits)`                      |
| `ais_bit_reader` | `BitReader::{u,i,b,string,skip}` over arbitrary packed bytes; asserts `position()` and `remaining()` after each |
| `ais_parser`     | Full `AisFragmentParser<Streaming>` pipeline (envelope → AIVDM wrapper → reassembler → armor → typed decode) |
| `ais_reassembler` | `AisReassembler` under arbitrary headers and ticks; asserts every fragment fed is completed, errored, counted in a discard record or held |
| `ais_tagged_parser` | `AisFragmentParser::next_tagged_message` over `Streaming` with built lines and ticks (envelope → TAG block group assembler → reassembler → typed decode); asserts both keep within their limits and a message has the TAG blocks of its lines |
| `tag_block_groups` | `TagBlockGroupAssembler` fed by `Streaming` with built lines and ticks; asserts every line fed is not grouped, in a complete group, errored, in a discard record or held |
| `nmea_0183_decode` | `marlin_nmea_envelope::parse` → `marlin_nmea_0183::decode`; asserts the only decode error is `NotEnoughFields` |
| `klv_decode`     | `marlin_klv::decode` and `precision_timestamp_us` over arbitrary bytes; asserts a set that decodes re-encodes and decodes to the same set |
| `klv_encode`     | `marlin_klv::encode` of an `St0601` built from the input, every field in any field state; asserts the bytes it gives decode, and re-encode to the same bytes |
| `klv_packets`    | `marlin_klv::packets` over arbitrary bytes; asserts the items tile the buffer, and that a UAS Datalink packet never fails `decode` for a fault the splitter ruled out |

## What is being fuzzed

The contract: **no panic on any input**. Each target feeds arbitrary
bytes, or lines and headers built from them, into the code its row
above names, and drains what that yields. A result and an error are
both acceptable outcomes; the only failure mode is a crash (panic, UB,
OOM). `nmea_0183_decode` adds a property: a typed decode
fails only for too few fields, never for a field's value.
`ais_reassembler` adds another: after every step, fragments fed =
completed + errored + discarded + held. `tag_block_groups` holds the
same count for lines, with the lines answered as not grouped, and
that the assembler keeps within its two limits. `ais_tagged_parser`
holds those limits and the reassembler's through the AIS parser, and
that the TAG block runs kept for a message read back as one run.
`envelope` adds more, each stated in the doc at the top of its file;
among them: a cleared `Streaming` yields what a new one yields; a stream that fits the buffer
yields the same, and leaves the same bytes unconsumed, whether it is fed
whole or in two parts; `OneShot` answers for a frame as `parse` does,
and yields nothing exactly when the frame holds no sentence and no
fault; feeds made before a pull are one frame, which gets one answer; a
frame never costs the next one. The KLV targets state their properties
in the doc at the top of each file, as every target does.

## Workspace relationship

The `fuzz/` directory is **excluded** from the main workspace (see the
`exclude` entry in the root `Cargo.toml`). This is because
cargo-fuzz injects nightly-only sanitizer flags, which would infect the
stable-toolchain build if the fuzz crate were a workspace member.
