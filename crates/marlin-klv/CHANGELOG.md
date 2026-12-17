# Changelog

All notable changes to `marlin-klv` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `packets(input)`: splits a buffer that holds several packets, a PES
  payload or a file of recorded metadata, into its packets before
  `decode` (ADR-0018). It returns `Packets`, an iterator of
  `Result<Packet, KlvSplitError>`. It reads the key and the outer length
  of each packet and no item, so it yields every packet whatever its
  key, and a packet that fails `decode` does not lose the ones after it.
  A `Packet` gives its `key()`, its `value()`, the whole packet as
  `as_bytes()`, which is what `decode` takes, and its `offset()` in the
  buffer.
- `KlvSplitError` (`#[non_exhaustive]`): the bytes `packets` could not
  frame as a packet. `NotAKey { offset, count }`: they do not begin
  with `06 0E 2B 34`. `Truncated { offset, count }`: a key that the
  buffer ends before the end of, which is a packet cut short or a wrong
  outer length. `LengthOverflow { offset, count }`: a key whose outer
  length no `usize` holds. Each covers a span of the buffer, and the
  walk goes on after it. A `Truncated` runs to the next whole packet,
  or to the end of the buffer when there is none, and the items of the
  walk tile the buffer. A caller that reads a stream in chunks stops at
  the first `Truncated` and carries the bytes from its `offset` over to
  the next chunk; the doc of `packets` has the rule. `offset()` and
  `count()` answer for any variant, and each variant is
  `#[non_exhaustive]` itself, so a pattern on one ends in `..`.
- `KlvDecodeError::RepeatedTag { tag }`: Tag 1 or Tag 2 occurs more than
  once in the set.
- `KlvDecodeError::TrailingBytes { offset, count }`: the input holds
  bytes after the end the outer length declares. `offset` is that end.
- `KlvDecodeError::ItemOverrun { tag, offset }`: an item runs past the
  end the outer length declares. `offset` is the first byte of the
  item, and `tag` is an `Option<u32>`: `None` when that end falls
  inside the tag.
- `KlvDecodeError::BadTag { offset }`: the tag of an item has a leading
  `0x80` byte or is above `u32::MAX`; see Changed. `offset` is the first
  byte of the tag.
- Each of the four new variants of `KlvDecodeError` is
  `#[non_exhaustive]` itself, so a pattern on one ends in `..`.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.4.md`](../../docs/migration-0.4.md).

- `St0601` and `TagInfo` are `#[non_exhaustive]` (ADR-0013), so a later
  version can type a further tag without a breaking release. Outside the
  crate a struct literal no longer compiles, with or without `..base`,
  and a pattern needs `..`; reading and assigning a field are unchanged.
  Build a set with `St0601::new` and assign its fields; a `TagInfo`
  comes from `tags()`.
- `KlvDecodeError::Truncated`, `KlvDecodeError::BadChecksum`,
  `KlvEncodeError::Unencodable` and `KlvEncodeError::OutOfRange` are
  `#[non_exhaustive]` on the variant (ADR-0013), so a later version can
  add a field to one. Outside the crate a pattern that names every
  field needs `..`, as in `BadChecksum { computed, embedded, .. }`, and
  none can be built: a test that compared a result with an error it
  built uses `matches!`. A variant without named fields is unchanged.
- The scaled fields of `St0601` end in a short token for their unit, as
  ADR-0014 names numbers: the fourteen in `_degrees` end in `_deg`
  (`sensor_latitude_deg`) and the five in `_meters` end in `_m`
  (`slant_range_m`). `platform_true_airspeed_mps` and `timestamp_us`
  keep their names. Types, units and values are unchanged.
- `precision_timestamp()` is renamed `precision_timestamp_us()`, for the
  microseconds it returns.
- `TagInfo.unit` is the token that ends the field name: `"deg"` where it
  was `"degrees"`, `"m"` where it was `"meters"` and `"us"` where it was
  `"microseconds"`; `"mps"` is unchanged. For a tag that has a unit,
  `name`, an underscore and `unit` now give the `St0601` field name for
  Tag 2 as well (`timestamp_us`).
- A scaled tag or Tag 65 that occurs more than once in one set decodes to
  `Invalid(Unparsable)`, and every occurrence's bytes are kept in
  `unknown` in wire order (ADR-0016). ST 0601 lets a set carry each of
  these tags once (requirement ST 0601.13-24) and no standard says which
  occurrence a receiver reads, so `decode` no longer picks one. Through
  0.3.0 the last readable occurrence took the field and the others left
  no trace. The rule holds whatever the occurrences are: two values, a
  wrong length beside a value (which kept the value), the sentinel, or
  the same bytes twice. In `unknown`, such a tag that is there once had
  the wrong length and one that is there more than once was repeated.
  `decode(encode(set)) == set` holds as before.
- `decode` fails a set that repeats Tag 1 or Tag 2, or whose final item
  is not Tag 1 (ADR-0016). Tag 1 shall be the final item (ST 0601.8-11),
  and both tags are single-use. A set with two Tag 2 items is
  `RepeatedTag { tag: 2 }`, where the last one used to give the
  timestamp while `precision_timestamp` returned the first. A set with
  an item after its Tag 1 is `MissingChecksum`, where the item used to
  be decoded with no checksum over it. A set with an earlier Tag 1 and a
  final one that verifies is `RepeatedTag { tag: 1 }`, where the earlier
  one used to be ignored, or to fail as `MissingChecksum` when it was
  not 2 bytes. `MissingChecksum` now means the set does not end with a
  2-byte Tag 1; its message says so. A set with several faults reports
  the first of: framing, `MissingChecksum`, `BadChecksum`, `RepeatedTag`
  for Tag 1, `RepeatedTag` for Tag 2, `BadTimestamp`.
  `precision_timestamp_us` is unchanged: it returns the first Tag 2 and
  checks nothing after it.
- The input to `decode` and to `precision_timestamp_us` is exactly one
  packet (ADR-0017). A set's items total its outer length (SMPTE ST 336,
  7.4). An input with bytes after the end the outer length declares is
  `TrailingBytes`, where the bytes used to be ignored: two packets back
  to back decoded to the first. An item whose length octets or value
  run past that end used to be read from the bytes after the packet
  when the input held them; that input is now `TrailingBytes` too.
  Where the input ends at the declared end the item was `Truncated` and
  is now `ItemOverrun`. `Truncated` now means only that the input is shorter
  than the key or the outer length demands. A caller that holds several
  packets in one buffer splits it with `packets` before `decode`; see
  Added. Framing is reported in the order
  `BadKey`; `Truncated` or `LengthOverflow` for the outer length;
  `TrailingBytes`; `BadTag`, `ItemOverrun` or `LengthOverflow` for an
  item; the other faults follow as above.
- A tag is read as ST 0601 encodes it, BER-OID, and is a `u32`
  (ADR-0029). A tag of 128 or above takes two bytes or more on the wire
  (ST 0601.19, 7.1): Tag 130 is `81 02`. `decode` and
  `precision_timestamp_us` read every tag as one byte through 0.3.0, so
  a set with one of Tags 128 to 143 failed to decode, or decoded with
  the first byte as the tag and the second as the length: the item
  `81 02 01 AA` came back in `unknown` as `(0x81, [01, AA])` and is now
  `(130, [AA])`. `encode` writes a tag
  from `unknown` in the fewest bytes. The type changes from `u8` to
  `u32` in `St0601::unknown`, `TagInfo::number`, `tag_name`,
  `tag_number`, `KlvEncodeError::Unencodable` and
  `KlvEncodeError::OutOfRange`; an integer literal pushed to `unknown`
  still compiles. A tag whose first byte is `0x80`, a padded spelling
  that ITU-T X.690, 8.19.2 forbids, fails the set with the new `BadTag`,
  and so does a tag above `u32::MAX`; `jmisb` and most other decoders
  read a padded tag as the number it spells. No field of `St0601` is
  typed for Tags 128 to 143; each is kept in `unknown`.

### Changed

- The message of `KlvDecodeError::BadKey` is "key is not the UAS
  Datalink Local Set key", where it said "local-set key is not the UAS
  Datalink LS UL". The variant and what it is returned for are
  unchanged.

## [0.3.0] - 2026-10-09

### Added

- `St0601::new(timestamp_us)`: a set carrying only the mandatory Tag 2
  timestamp, every optional field `NotAvailable` and `unknown` empty.
  `decode` builds through it.
- `KlvEncodeError` (`#[non_exhaustive]`): `Unencodable { tag, kind }` for a
  field state the tag cannot carry on the wire and `OutOfRange { tag }` for
  a value outside the tag's engineering range or NaN.
- Re-exports of `marlin_field::{FieldState, Invalid, Kind, RawCode}` at
  the crate root; the crate depends on `marlin-field` from 0.3.0.
- `KlvDecodeError::MissingChecksum` and `KlvDecodeError::BadTimestamp`,
  the two structural failures a set can have besides framing and a
  checksum mismatch.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.3.md`](../../docs/migration-0.3.md).

- Every scaled tag is a `FieldState<f64>` field in engineering units,
  named as the former accessor (`sensor_latitude_degrees`,
  `slant_range_meters`, `platform_true_airspeed_mps`), and `version` is a
  `FieldState<u8>`. The raw-count fields, the twenty getter/setter pairs
  and `Default` are gone: build with `St0601::new` and assign a field
  directly (`set.sensor_latitude_degrees = FieldState::Value(60.1768)` or
  `60.1768.into()`); `value()` is the one-line migration where a getter
  was read. The wire count survives only inside `SenderError`; a client
  that wants counts calls `encode`. `TagInfo.name` keeps the base name
  (`sensor_latitude`).
- An omitted tag decodes to `NotAvailable` on the field itself, no
  `Option`.
- The ST 0601 sentinel on a signed tag (`i16::MIN` on Tags 6 and 7,
  `i32::MIN` on Tags 13, 14, 19, 23, 24, 40 and 41) decodes to
  `SenderError(RawCode)` with the raw code, where the accessor used to
  return `None` and the raw field kept the count.
- A known tag with the wrong wire length (Tag 65 included) decodes to
  `Invalid(Unparsable)` on its field **and** keeps its bytes in `unknown`,
  where it used to land in `unknown` alone; re-encode stays byte-exact.
  When the same tag also occurs with the right length, the readable
  occurrence keeps the field (last readable wins) and the wrong-length
  bytes still ride in `unknown`, so re-decoding the re-encoded set gives
  the same set.
- `decode` fails with `BadTimestamp` when Tag 2 is absent (the set used to
  decode with `timestamp_us` 0) or not 8 bytes (used to be `Truncated`
  with a fabricated offset), and with `MissingChecksum` when Tag 1 is
  absent (used to be `BadChecksum { computed: 0, embedded: 0 }`) or not 2
  bytes (used to be `Truncated`). `precision_timestamp` reports a
  wrong-length Tag 2 as `BadTimestamp` too. `Truncated` now means only
  that the input ends early. The `KlvDecodeError` docs state the
  rule: a decode fails for a structural reason only; a field's value never
  fails the set.
- `encode` and `encode_to_bytes` return `Result<_, KlvEncodeError>`. Per
  field state: a value emits its range-checked count, `NotAvailable`
  omits the tag, `SenderError` emits the tag's own sentinel,
  `Invalid(Unparsable)` emits nothing for the typed tag (its bytes ride in
  `unknown`); `AtLeast`, `Invalid(Undefined)`, a `SenderError` whose code
  is not the tag's own indicator, and any `SenderError` on an unsigned
  tag or Tag 65 are `Unencodable`. On `Err` the output buffer is untouched.
- Clamp-on-encode and NaN-to-minimum are gone: a value outside the tag's
  range (inclusive at both ends, checked before rounding) or NaN is
  `OutOfRange`, where it used to be clamped (NaN to the range minimum).
- `Error` is renamed `KlvDecodeError`. Every public error type in the
  workspace now carries its crate's prefix, with an operation word where a
  crate has more than one (ADR-0010); the variants are unchanged.

## [0.2.0] - 2026-10-08

No behavioral changes. Lockstep version bump with the workspace release that
removes the per-crate `Parser` enums and adds the AIS Type 9 and Type 21
decoders.

## [0.1.4] - 2026-07-07

No behavioral changes. Lockstep version bump with the workspace release that
adds HDG/TTM/TLL sentence decoders to `marlin-nmea-0183`.

## [0.1.3] - 2026-07-07

### Added

- Tag-registry inspection API, sourced from the codec's own table so it cannot
  drift from `decode`: `tags() -> &[TagInfo]` (all 22 decodable tags — the 20
  scaled tags plus Tag 2 timestamp and Tag 65 version, in ascending order),
  `tag_number(name) -> Option<u8>`, and `tag_name(number) -> Option<&str>`.
  `TagInfo` carries the wire number, the `St0601` field base name (e.g.
  `sensor_latitude`), and the engineering unit (`degrees` / `meters` / `mps` /
  `microseconds`, or `None`). Tag 1 (checksum) is framing and never listed.

### Changed

- Dropped the stale hardcoded `html_root_url` doc attribute (docs.rs sets the
  root automatically). No API impact.

## [0.1.2] - 2026-07-06

### Added

- Initial release of `marlin-klv` — a sans-I/O, `no_std` MISB ST 0601
  (UAS Datalink Local Set) KLV encoder and decoder. Standalone leaf crate
  with no dependency on `marlin-nmea-envelope` (KLV is not NMEA-framed).
  First published at 0.1.2 to stay in lockstep with the workspace release.
- `encode(&St0601, &mut Vec<u8>)`, `decode(&[u8]) -> St0601`, and a cheap
  checksum-free `precision_timestamp(&[u8])` Tag 2 peek. Optional `bytes`
  feature adds `encode_to_bytes`.
- `St0601` stores raw wire integers with engineering-unit accessor pairs
  (degrees / meters / m·s⁻¹) that clamp to range on encode and honour the
  ST 0601 `i16::MIN` / `i32::MIN` sentinels (returning `None`) on decode.
- 20 scaled ST 0601 tags — platform heading/pitch/roll/true-airspeed,
  sensor lat/lon/altitude/FOV/relative pointing, slant range, target
  width, frame-center lat/lon/elevation, target-location lat/lon/elevation
  — plus framing Tag 2 (precision timestamp), Tag 65 (LS version), and
  Tag 1 (16-bit BCC checksum). Unknown tags round-trip verbatim; a known
  tag with an unexpected wire length degrades to the unknown-tag path
  rather than erroring. Tag 2 with a malformed length is the strict
  exception (a defaulted timestamp would fabricate data).
- `Error` (non-exhaustive, `thiserror`-derived, `Clone`): truncated
  input, BER length overflow, checksum mismatch, wrong local-set key.
- Legacy ST 0601 linear scaling only (ST 1201 IMAPB is out of scope for
  this release). `libm::round` provides round-half-away-from-zero under
  `no_std`.
- `cargo-fuzz` target `klv_decode` asserting the decoder never panics.
