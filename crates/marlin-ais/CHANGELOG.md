# Changelog

All notable changes to `marlin-ais` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `ShipType`, `ShipCategory`, `HazardCategory` and `ShipSubtype`
  (re-exported from the crate root): the ship type of ITU-R M.1371-6
  Table 51. `ShipType::category()` gives one of 27 ship categories
  (what the ship is, or what it is engaged in), `hazard()` the hazard
  category X, Y, Z or OS where the code states one, `subtype()` one of
  24 ship subtypes (an ice breaker, a cruise ship, a container ship)
  where the code states one, and `code()` the Table 51 code.
  `ShipType::from_code` builds one from a code (ADR-0015).
- `TagBlocks`, `TagBlock`, `Line`, `EnvelopeError` and `SentenceSource`
  are re-exported from the crate root, beside `RawSentence` and the
  sentence sources. A crate that depends on `marlin-ais` alone can
  name the types of `RawSentence::tag_blocks` and of the line that the
  `next_line` of a source yields, match the error
  `AisError::Envelope` carries, and feed and pull a source.
- `Grouping` and `EnvelopeGroupError` are re-exported from the crate
  root: what `grouping()` on `TagBlocks` and `TagBlock` returns for the
  `g:` field of a TAG block group. See the `marlin-nmea-envelope`
  changelog.
- `TagBlockGroupAssembler`, `Grouped`, `TagBlockGroup`, `DiscardedGroup`
  and `GroupDiscardCause` are re-exported from the crate root: the
  assembler of TAG block groups and what it returns. The parser of this
  crate pulls sentences and does not use it; a caller that wants the
  groups pulls lines from a source and feeds them. See the
  `marlin-nmea-envelope` changelog.
- `DiscardedPartial` and `DiscardCause` (re-exported from the crate
  root): the record of a partial the reassembler discarded, with the
  `cause` (`Replaced`, `TimedOut`, `Evicted`, `OutOfOrder`), the
  `fragments` the partial held, and its `channel` and `sequential_id`.
  With the records, every fragment fed to `AisReassembler` is accounted
  for: fragments fed = completed + errored + discarded + held
  (ADR-0020).
- `AisReassembler::held_fragments()`: the fragments in the partials
  currently held, the last term of that count.
- `AisMessage::repeat_indicator` (`u8`): the repeat indicator
  of the payload (bits 6-7), 0 to 3, for every message type including
  `AisMessageBody::Other`. `decode_message` reads it, so a caller no
  longer reads the bits itself.
- A one-shot parser decodes a sentence that several TAG blocks precede,
  where it yielded `AisError::Envelope`. See the `marlin-nmea-envelope`
  changelog.
- `AivdmHeader::new(fragment_count, fragment_number, payload)` builds
  a header without a sentence, to feed `AisReassembler::feed_fragment`.
  The other fields start as `!AIVDM,n,m,,,payload,0` gives them: not own
  ship, no sequential id, no channel, no fill bits. A header with a
  fragment count above 1 needs `sequential_id` assigned, or the
  reassembler answers `AisError::MalformedWrapper`.
- Types 4 (base station report) and 11 (UTC/date response) decode to
  `BaseStationReport` through the new `AisMessageBody::Type4` and
  `AisMessageBody::Type11` variants. The floor
  `BASE_STATION_REPORT_BITS` is 168. Both types used to surface as
  `AisMessageBody::Other`.
- Type 27 (long-range AIS broadcast) decodes to `LongRangePositionReport`
  through the new `AisMessageBody::Type27` variant. The floor
  `LONG_RANGE_POSITION_REPORT_BITS` is 96. Type 27 used to surface as
  `AisMessageBody::Other`.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.4.md`](../../docs/migration-0.4.md).

- `ship_type` on `StaticAndVoyageA`, `ExtendedPositionReportB` and
  `StaticDataB24B` is `FieldState<ShipType>`; it was `FieldState<u8>`.
  `ShipType::code()` reads the code. The codes 100 to 255, which are
  outside Table 51, are `Invalid(Undefined(RawCode(code)))`; they were
  values. Codes 1 to 99 stay values, the ones the table reserves
  included: 87 is a tanker with no hazard category and no ship subtype
  stated.
- `AisVersion::Itu1371v6` replaces `AisVersion::Future`, which is
  removed. It is code 3 of the Type 5 AIS version indicator, which
  ITU-R M.1371-6 Table 50 gives as compliant with edition 6 or later,
  where edition 5 gave a future edition. What decodes to it is
  unchanged.
- `AisError::ReassemblyDiscarded(DiscardedPartial)` replaces
  `AisError::ReassemblyTimeout`, which is removed. One is queued for
  every discarded partial, from `AisReassembler::take_pending_error` and
  `AisFragmentParser::next_message`. A timeout and an eviction, which
  both gave `ReassemblyTimeout`, are told apart by `cause`.
- A replacement (a new fragment 1 on a channel and sequential id that
  has a partial open) queues a record. It was silent.
- A fragment out of order on an open partial gives two results: its own
  `ReassemblyOutOfOrder` as before, then the record of the partial it
  discarded. A continuation with no partial on its key still gives the
  one error.
- `AisReassembler::in_flight()` is renamed `held_partials()`.
- Eleven fields end in the token of their unit, as ADR-0014 names
  numbers. `speed_over_ground` is `speed_over_ground_kn` and
  `course_over_ground` is `course_over_ground_deg`, on `PositionReportA`,
  `PositionReportB`, `ExtendedPositionReportB` and
  `SarAircraftPositionReport`; `true_heading` is `true_heading_deg`, on
  the first three. Only the names change.
- `AisMessage` is `#[non_exhaustive]` and has the new
  `repeat_indicator` field: a struct literal outside the crate no longer
  compiles, and a pattern on it needs `..`.
- `decode_message` (and so `decode` and `AisFragmentParser`) needs 8
  bits, the message type and the repeat indicator. A 6- or 7-bit payload
  of a type the crate does not decode gives
  `AisError::PayloadTooShort`. It gave `AisMessageBody::Other`.
- A streaming parser yields `AisError::Envelope` for a sentence that
  never finishes, and keeps the sentence after it: a stream that starts
  inside a TAG block, or a truncated sentence, no longer costs later
  sentences. See the `marlin-nmea-envelope` changelog.
- A one-shot parser yields `AisError::Envelope` for a frame with a
  truncated sentence and at most one TAG block, where it yielded
  nothing, and keeps the frame after it: a truncated sentence no longer
  costs the next one. See the `marlin-nmea-envelope` changelog.
- After a truncated fragment of a multi-sentence message, the fragment
  directly after it is now pulled and yields `ReassemblyOutOfOrder`, as
  it already did after a fragment with a wrong checksum. It was joined
  to the truncated one and lost with it; when it carried a TAG block, a
  streaming parser yielded nothing more until the feed went without a
  TAG block for longer than the buffer holds. See the
  `marlin-nmea-envelope` changelog.
- `AivdmHeader`, `ReassembledPayload` and the eight body structs
  (`PositionReportA`, `PositionReportB`, `ExtendedPositionReportB`,
  `StaticAndVoyageA`, `StaticDataB24A`, `StaticDataB24B`,
  `SarAircraftPositionReport`, `AidToNavigationReport`) are
  `#[non_exhaustive]` (ADR-0013), so a later version can add a field.
  Outside the crate a struct literal no longer compiles, with or without
  `..base`, and a pattern needs `..`; reading and assigning a field are
  unchanged. Build an `AivdmHeader` with `AivdmHeader::new`; the others
  are what the reassembler and the decoder return. `Dimensions` and
  `Eta` are unchanged.
- `AisReassembler::feed_fragment_tagged`: reassembly keyed on the TAG
  block group. A fragment with a valid `g:part-total-id` parameter joins
  the group `(source, id)`, with the source from the `s` parameter, so
  two stations that reuse one sequential id and channel on a merged feed
  decode separately. Group fragments may arrive out of order. Without a
  `g` parameter, or when its part and total differ from the AIVDM header,
  the fragment keeps the `(channel, sequential_id)` key and the strict
  ordering. Group partials share the slot limit and the timeout.
- `AisMessage::tag_block` and `ReassembledPayload::tag_block`: the TAG
  block of the first sentence of the message, as an `OwnedTagBlock`.
  `AisFragmentParser` and `decode` fill it.
- Re-exports of `marlin_nmea_envelope::{OwnedTagBlock, TagBlock,
  TagGroup}`.
- A payload length policy (ADR-0020). `AisDecodeOptions` carries a
  `ShortPayload` policy (`Reject`, the default, or `Pad { max_bits }`)
  and a `LongPayload` policy (`Accept`, the default, or `Reject`), and
  every typed message type applies it against its layout of
  `floor..=ceiling` bits. `decode_message_with`, `decode_with`,
  `AisFragmentParser::with_options`, `AisFragmentParser::options` and
  `AisFragmentParser::set_options` take or return the options;
  `decode_message`, `decode` and every other constructor use the
  default, which decodes as before.
- `AisMessage::corrections`: each `AisCorrection` the decoder made so
  that the payload fits its layout, under every policy.
  `PaddedShort { floor_bits, total_bits }` reports a zero-padded short
  payload and `IgnoredTrailing { ceiling_bits, total_bits }` a long one
  whose trailing bits were ignored. A long payload accepted under the
  default options now reports `IgnoredTrailing`; it used to give no
  signal.
- `AisError::PayloadAboveCeiling { msg_type, ceiling_bits, total_bits }`:
  a payload above its type's ceiling under `LongPayload::Reject`. Its
  message reads "Type 27 payload has 168 bits, above the 96-bit
  ceiling".
- `AisError::PayloadBelowFloor { msg_type, floor_bits, total_bits }`: a
  payload below its type's floor that the length policy does not pad. Its
  message reads "Type 18 payload has 162 bits, below the 168-bit floor",
  so a caller can log or count the failure without a second parse.

### Changed (BREAKING)

- `AisMessage` and `ReassembledPayload` have a new public field,
  `tag_block`. Code that builds either struct with a struct literal, or
  that destructures one without `..`, must add the field.
- `AisMessage` has a new public field, `corrections`. Code that builds
  it with a struct literal, or that destructures it without `..`, must
  add the field.
- `decode_message`, `decode`, their `_with` forms and
  `AisFragmentParser` fail a payload below its type's floor with
  `AisError::PayloadBelowFloor`, where they used to return
  `PayloadTooShort`. Code that matches `PayloadTooShort` to find a short
  message must match `PayloadBelowFloor` too. `PayloadTooShort` is left
  for a payload with no message type to name: fewer than the 6 bits of
  the type, a fill-bits count larger than the payload, or a per-type
  `decode_*` function called directly, which keeps its behavior.

## [0.3.0] - 2026-10-09

### Added

- `Timestamp` and `PositioningStatus` (re-exported from the crate root):
  the decoded timestamp field of Types 1/2/3, 9, 18, 19 and 21, a
  second or one of the three positioning-system statuses (manual input,
  dead reckoning, inoperative), where the field used to be a raw `u8`.
  `PositioningStatus::code()` returns the 6-bit wire code.
- Re-exports of `marlin_field::{FieldState, Invalid, Kind, RawCode}` at
  the crate root; the crate depends on `marlin-field` from 0.3.0.
- Type 5 payloads of 420 and 422 bits decode. Transmitters in the wild
  ship them, and they used to fail with `PayloadTooShort`; the floor
  `STATIC_VOYAGE_A_BITS` is 420. On such a payload the destination holds
  the whole characters transmitted (the partial character is dropped)
  and `dte` is not available because bit 422 lies past the payload.

### Fixed

- The `imo_number` doc comment claimed the range `1..=999_999_999`; ITU
  defines the whole 30-bit range, flag-state numbers included, and the
  decoder always passed every non-zero code through.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.3.md`](../../docs/migration-0.3.md).

- Every field the wire can put in a non-value state is a `FieldState<T>`
  instead of an `Option<T>`, a bare `u8` or a bare enum: a not-available
  code is `NotAvailable`, an over-range code is `AtLeast(bound)` with
  the bound in engineering units, and a code inside the field's width
  that ITU-R M.1371-5 leaves undefined is `Invalid(Undefined(RawCode))`
  with the wire integer as the raw code. `value()` is the one-line
  migration where `Option<T>` was read before. One-bit flags, the MMSI,
  the radio status, the AtoN status, `AisVersion`, `AtonType`,
  `AltitudeSensor` and `Type24BExtent::MothershipMmsi` are plain fields
  and keep their bare types. Per rule:
  - Longitude and latitude: `+181°` / `+91°` → `NotAvailable`; any
    other code beyond ±180° / ±90° → invalid with the raw code in
    1/10 000 minute.
  - Course over ground: `3600` → `NotAvailable`; `3601..=4095` →
    invalid. True heading: `511` → `NotAvailable`; `360..=510` →
    invalid.
  - Vessel speed over ground (Types 1/2/3, 18, 19): `1023` →
    `NotAvailable`; `1022` → `AtLeast(102.2)`, where it used to decode
    as the plain value 102.2. Type 9 speed over ground and altitude:
    `1023` / `4095` → `NotAvailable`; `1022` / `4094` → `AtLeast(1022)`
    / `AtLeast(4094)`, where they used to pass through as values.
  - Draught: `0` → `NotAvailable`; `255` → `AtLeast(25.5)`, where it
    used to decode as the plain value 25.5.
  - `Dimensions` members: `0` → `NotAvailable`; `511` / `63` →
    `AtLeast(511)` / `AtLeast(63)`, where they used to pass through as
    values. `Eta` members: month `0`, day `0`, hour `24`, minute `60`
    → `NotAvailable`; month `13..=15`, hour `25..=31`, minute `61..=63`
    → invalid. Both structs lose `Default`.
  - IMO number: `0` → `NotAvailable`; every other 30-bit code is a
    value.
  - `ship_type` (Types 5, 19, 24 Part B) is `FieldState<u8>`: `0` →
    `NotAvailable`; every other code, Table 53's regional and reserved
    ranges included, is a value.
  - `navigation_status`, `special_maneuver` and `epfd` are
    `FieldState<E>`: `15` / `0` / `0` → `NotAvailable`; the reserved
    codes `9..=13` / `3` / `9..=14` → invalid with the raw code.
  - `rate_of_turn` is `FieldState<RateOfTurn>`: `-128` →
    `NotAvailable`; `±127` stays `RateOfTurn::NoIndicator`, a value.
  - `timestamp` is `FieldState<Timestamp>`: `60` → `NotAvailable`;
    `61..=63` → `Timestamp::PositioningStatus`, a value; `0..=59` →
    `Timestamp::Second`.
  - `vessel_name`, `call_sign`, `destination`, `vendor_id` and the Type
    21 `name` are `FieldState<String>`: all padding → `NotAvailable`.

  Exceptions and removals that come with the rule:
  - `NavStatus::NotDefined` and `NavStatus::Reserved(u8)`,
    `ManeuverIndicator::NotAvailable` and `ManeuverIndicator::Reserved`,
    `EpfdType::Undefined` and `EpfdType::Reserved(u8)` are removed: the
    not-available code is the field state and a reserved code is the
    invalid field state with the raw code. `code()` loses those arms.
    The three enums stay `#[non_exhaustive]`.
  - `marlin_ais::sentinel` leaves the public API: the state a field is
    in is on the field, so there is no code to compare against. The
    0.2.0 constant `SOG_OVER_RANGE_KN` is gone with it; the bound is
    inside `AtLeast`.
  - Type 5 `dte` is `FieldState<bool>`: `NotAvailable` on a 420- or
    422-bit payload (see Added), `Value` from 423 bits. Types 9 and 19
    keep `dte: bool`: their floors cover the bit.
  - `AisError`'s docs state the failure rule: a decode fails only for
    framing, the wrapper, the armor, a payload below the floor or
    reassembly; a field's value never fails the message.

## [0.2.0] - 2026-10-08

### Added

- Re-exports of `marlin_nmea_envelope::{OneShot, Parser, Streaming}`,
  beside the existing `RawSentence` re-export, so a caller needs no
  direct dependency on the envelope crate to build a source.

- `marlin_ais::sentinel` — public wire codes for "not available" and
  "this value or higher" (position, SOG, COG, heading, ROT, altitude,
  dimensions, timestamp) so consumers stop hardcoding them.
- `is_auxiliary_craft_mmsi` — whether an MMSI is a `98MIDxxxx` auxiliary
  craft (gpsd / USCG convention, ADR-0002).
- `code()` on `NavStatus`, `ManeuverIndicator` and `EpfdType` returns the
  wire code the variant was decoded from.
- `Dimensions` implements `Default` (all fields `None`).
- `RateOfTurn` and `TurnDirection` (re-exported from the crate root):
  the decoded Type 1/2/3 rate-of-turn field.
- `Type24BExtent` (re-exported from the crate root): what the 30-bit
  extent field of a Type 24 Part B holds.
- `StaticDataB24B.epfd` — the EPFD type at bits 162–165, which the
  decoder used to drop.
- Type 9 (standard SAR aircraft position report) decodes to
  `SarAircraftPositionReport` via `AisMessageBody::Type9` instead of
  landing in `Other` (ITU-R M.1371-5 Annex 8 §3.7, Table 59). Altitude
  and speed over ground are whole-unit `Option<u16>` (4095 / 1023 not
  available → `None`; 4094 m and 1022 kn over-range kept, ADR-0001);
  `AltitudeSensor::{Gnss, Barometric}` names the sensor bit; DTE,
  assigned and RAIM flags and the 20-bit radio status are exposed.
  `decode_sar_aircraft_position_report`, `AltitudeSensor`,
  `SarAircraftPositionReport` and `SAR_AIRCRAFT_POSITION_REPORT_BITS`
  are re-exported from the crate root.
- Type 21 (aid-to-navigation report) decodes to `AidToNavigationReport`
  via `AisMessageBody::Type21` instead of landing in `Other` (ITU-R
  M.1371-5 Annex 8 §3.19, Tables 73 and 74). The crate's first
  variable-length decoder: the 20-character name joins the optional
  extension (`min(14, (total_bits − 272) / 6)` characters, alignment
  spare ignored) and is trimmed of trailing `@` / spaces into
  `name: Option<String>`; an embedded `@` is kept. Payloads over 360 bits
  are tolerated, under 272 are `PayloadTooShort`. `AtonType` names all
  32 Table 74 codes with `code()`, `is_fixed()` (5–19) and
  `is_floating()` (20–31); `dimensions` reuses `Dimensions` (all-`None`
  for virtual AtoN); the off-position, virtual, assigned and RAIM flags
  and the raw 8-bit `aton_status` are exposed.
  `decode_aid_to_navigation_report`, `AidToNavigationReport`, `AtonType`
  and `AID_TO_NAVIGATION_REPORT_BITS` are re-exported from the crate root.

### Fixed

- `AisReassembler` now looks up continuation fragments by
  `(channel, sequential_id)`, as the first fragment already was. Two
  multi-sentence messages sharing a sequential id on channels A and B
  used to collide: the second channel's continuation matched the first
  channel's partial, raised a channel mismatch, and both messages were
  lost. Both now reassemble. A continuation fragment with no partial on
  its own key is still `ReassemblyOutOfOrder`.
- The ITU citations in the rustdoc and in this changelog were wrong.
  The `§5.3.x` numbers pointed at Annex 2 transport clauses or at
  nothing; they now name the Annex 8 section and table (ITU-R
  M.1371-5). The 6-bit armor citation now names IEC 61162-1, which
  defines it.
- The crate docs and README described the typed decoders and
  reassembly as still to come. They now list the supported message
  types.

### Changed (BREAKING)

- The `Parser` source-mode enum is removed. `AisFragmentParser<P>`
  now covers that case by wrapping `marlin_nmea_envelope::Parser`,
  which implements `SentenceSource` (ADR-0005), and the whole wrapper
  API (`with_reassembler`, `reassembler()`, `inner()`, `tick`) is
  available in that form. Replacements: `Parser::one_shot()` →
  `AisFragmentParser::new(OneShot::new())`; `Parser::streaming()` →
  `AisFragmentParser::new(Streaming::new())`;
  `Parser::streaming_with_capacity(n)` →
  `AisFragmentParser::new(Streaming::with_capacity(n))`. For a source
  mode chosen at runtime, pass `Parser::one_shot()` or
  `Parser::streaming()` from the envelope crate as the source.

- `PositionReportA.rate_of_turn` is `Option<RateOfTurn>` instead of
  `Option<f32>`. Raw `0..=±126` decode to `RateOfTurn::DegPerMin(f32)` as
  before; raw `±127` now decode to `RateOfTurn::NoIndicator(TurnDirection)`
  ("turning right/left at more than 5° per 30 s, no turn indicator",
  ITU-R M.1371-5 Table 48) instead of a fabricated ±720 °/min. `None`
  still means the `−128` not-available sentinel (ADR-0001).
- `StaticDataB24B.dimensions: Dimensions` is replaced by
  `extent: Type24BExtent`. For an auxiliary-craft MMSI (`98MIDxxxx`,
  `is_auxiliary_craft_mmsi`) the 30 bits are the mother ship's MMSI and
  decode to `MothershipMmsi(u32)` verbatim; they used to be misread as
  dimensions (gpsd / USCG convention, ADR-0002). Every other MMSI decodes
  to `Dimensions(..)` exactly as before.
- `AisError::ReassemblyChannelMismatch` removed: with channel-keyed
  lookups the branch is unreachable. Match on `ReassemblyOutOfOrder`
  instead.
- `AisError::UnknownMessageType` removed: it was never emitted; unrouted
  message types surface as `AisMessageBody::Other`.
- `Type24Part` removed: it was never constructed. `decode_static_data_b`
  already names the part by variant, `StaticDataB::{PartA, PartB,
  Reserved}`, and `Reserved { part_code }` carries the raw code.
- The reassembly clock is reassembler state (ADR-0004).
  `AisReassembler::tick(now_ms)` now also stores `now_ms`, and
  `feed_fragment` stamps the partial it touches with the last ticked
  time; `feed_fragment_at` is removed. `AisFragmentParser` and `Parser`
  gain `tick(now_ms)` and lose `next_message_at`: replace
  `p.next_message_at(t)` with `p.tick(t); p.next_message()`. A partial
  opened before the first tick has no stamp and is retired only by the
  slot cap, as unstamped partials were before.

## [0.1.4] - 2026-07-07

No behavioral changes. Lockstep version bump with the workspace release that
adds HDG/TTM/TLL sentence decoders to `marlin-nmea-0183`.

## [0.1.3] - 2026-07-07

No behavioral changes. Lockstep version bump with the workspace release that
extends `marlin-klv` with a tag-registry inspection API. Dropped the stale
hardcoded `html_root_url` doc attribute (docs.rs sets the root automatically).

## [0.1.2] - 2026-07-06

No behavioral changes. The version bump tracks the workspace release that
adds the new `marlin-klv` crate (MISB ST 0601 KLV encoder/decoder).

## [0.1.1] - 2026-05-08

### Fixed

- **Type 24 Part A decoder rejected every spec-canonical 160-bit
  payload** with `AisError::PayloadTooShort`. The previous floor of
  168 bits was Part B's size; ITU-R M.1371-5 Annex 8 §3.22, Table 78
  specifies Part A as 6 + 2 + 30 + 2 + 120 = 160 bits exactly. Real-world transmitters
  emit Part A at 160 bits with no padding; v0.1.0 silently dropped all
  such frames. Reported via the Python bindings against a 161-sentence
  batch from a public AIS feed.

### Changed (BREAKING)

- `STATIC_DATA_B_BITS` (the wrong-for-Part-A constant) is replaced by
  two part-specific constants: `STATIC_DATA_B_24A_BITS = 160` and
  `STATIC_DATA_B_24B_BITS = 168`. The dispatcher and per-part decoders
  now use the correct minimum for each part. Callers that referenced
  the public re-export at `marlin_ais::STATIC_DATA_B_BITS` must switch
  to one of the two new names.
- `AisError::PayloadTooShort` error message is now "payload too short
  for the chosen decoder" (was "fill-bits count exceeds payload size",
  which only described the armor-decoder case and was misleading when
  the variant surfaced from a per-type decoder).

## [0.1.0] - 2026-04-28

### Added

- Initial release of `marlin-ais` — typed sans-I/O decoders for AIS
  (AIVDM/AIVDO) messages, built on `marlin-nmea-envelope`
- `AisError` (non-exhaustive, `thiserror`-derived) covers envelope,
  armor, wrapper, and reassembly failure modes
- 6-bit ASCII armor codec per IEC 61162-1
  (`armor::decode`, `armor::decode_char`)
- `BitReader<'a>` with width-aware unsigned, two's-complement signed,
  boolean, and AIS-Table-47 string readers; past-end reads yield
  saturating zeros (panic-free contract)
- `AivdmHeader` and `parse_aivdm_wrapper` — fragment count, sequential
  id, channel, payload, fill bits; `is_own_ship` distinguishes `!AIVDM`
  from `!AIVDO`
- Typed decoders for the v0.1 message set:
  - Type 1/2/3: `PositionReportA` with `NavStatus`, `ManeuverIndicator`,
    sign-preserved ROT, and lat/lon/COG/heading sentinels surfaced as
    `None`
  - Type 5: `StaticAndVoyageA` with `AisVersion`, `Eta`, and per-sub-field
    sentinels (424-bit payload)
  - Type 18: `PositionReportB` with Class B capability flags
  - Type 19: `ExtendedPositionReportB`, the Class B extended position
    report with the static tail (name, ship type, dimensions, EPFD).
    312 bits, ITU-R M.1371-5 Annex 8 §3.17, Table 71
  - Type 24A / 24B: `StaticDataB24A`, `StaticDataB24B`, and a
    `decode_static_data_b` dispatcher that routes on the part-number field
- Shared `Dimensions`, `EpfdType`, and `trim_ais_string` helpers
- `AisMessage` wrapper carrying `is_own_ship` plus an `AisMessageBody`
  enum. Top-level `decode_message(bits, total_bits, is_own_ship)`
  primitive and `decode(&RawSentence)` single-fragment convenience.
  Unrouted types surface as `Other { msg_type, raw_payload, total_bits }`
- `AisReassembler` — per-channel per-sequential-id buffers,
  in-order enforcement, channel-mismatch detection, bounded-slot eviction
  (`DEFAULT_MAX_PARTIALS = 16`), and optional clock-based TTL via
  `with_timeout_ms` / `feed_fragment_at` / `tick(now_ms)`. The caller
  owns the clock so the crate stays sans-I/O and `no_std`. A
  `VecDeque<AisError>` pending queue surfaces one `ReassemblyTimeout` per
  evicted fragment when several expire at once
- `AisFragmentParser<P>` generic wrapper plus a runtime-dispatch `Parser`
  enum. Composes envelope → `parse_aivdm_wrapper` → `AisReassembler` →
  `armor::decode` → `decode_message` into one `feed` / `next_message`
  loop; `next_message_at(now_ms)` drives the reassembler clock for
  time-based expiry
- `cargo-fuzz` targets: `ais_armor`, `ais_bit_reader`, `ais_parser`.
  15-second smoke runs reached 9 M / 1.5 M / 1.25 M executions with zero
  panics. `just fuzz-smoke-all` and `just fuzz-release` wrap the set
