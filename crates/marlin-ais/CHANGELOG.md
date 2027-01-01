# Changelog

All notable changes to `marlin-ais` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Types 4 and 11 decode: `decode_base_station_report`,
  `BaseStationReport`, `UtcDateTime`, `TransmissionControl` and
  `BASE_STATION_REPORT_BITS` (168), with the variants
  `AisMessageBody::Type4` and `AisMessageBody::Type11`. Both message
  types arrived as `AisMessageBody::Other`. A Type 4 is a base station
  report and a Type 11 the UTC and date response of a mobile station;
  they share one layout (ITU-R M.1371-6 §A7-3.2, Table 49) and one body
  struct, and the variant says which was sent.
  - `utc_date_time` is a `UtcDateTime` of six members, each a field
    state with its own not-available code, as `Eta` has four: a report
    can carry a date without a time of day. A year from 10000 to 16383
    is invalid with the raw code. The members are not checked against
    each other.
  - `transmission_control` is the bit by which a base station tells
    the Class A stations in its coverage area to transmit Type 27 or
    to stop: `TransmissionControl::Stop` (0) or `Request` (1), with
    `code()`. gpsd reads the bit as spare. A station built before the
    standard had Type 27 sends 0 and reads as `Stop`.
  - The floor is 168 bits and the bits past it are ignored. The 9
    spare bits are not read.
  See [Types 4 and 11 are decoded](../../docs/migration-0.4.md#types-4-and-11-are-decoded).
- Type 27 decodes: `decode_satellite_message`, `SatelliteMessage`,
  `PositionLatency` and `SATELLITE_MESSAGE_BITS` (96), with the variant
  `AisMessageBody::Type27`. The message type arrived as
  `AisMessageBody::Other`. A Type 27 is the AIS satellite message, which
  a Class A or Class B "SO" station sends for detection at long range
  (ITU-R M.1371-6 §A7-3.25, Table 83). Before edition 6 the standard
  named it the long-range broadcast message.
  - `speed_over_ground_kn` is a `FieldState<u8>` in whole knots and
    `course_over_ground_deg` a `FieldState<u16>` in whole degrees,
    where a Class A position report has an `f64` under the same names.
    Speed 62 is `AtLeast(62)`, "62 knots or faster". A course from 360
    to 510 is invalid with the raw code.
  - `longitude_deg` and `latitude_deg` are sent in 1/10 minute and read
    in degrees. 181° and 91° are not available, and a station also
    sends them for a position older than 6 hours. The raw code of an
    invalid position is in 1/10 minute.
  - `position_latency` is the bit that says whether the position is
    less or more than 5 seconds old:
    `PositionLatency::LessThan5Seconds` (0) or `GreaterThan5Seconds`
    (1), with `code()`. gpsd and libais name the bit GNSS.
  - The floor is 96 bits and the bits past it are ignored: receivers
    also hand the message over at 168 bits. The spare bit is not read.
  - The repeat indicator is not checked. The standard asks for 3 on
    every Type 27, stations send others, and
    `AisMessage::repeat_indicator` has what was sent.
  See [Type 27 is decoded](../../docs/migration-0.4.md#type-27-is-decoded).
- `ChecksumPolicy` is re-exported from the crate root, beside the
  sentence sources. A crate that depends on `marlin-ais` alone can
  build a source that yields a sentence with no checksum,
  `OneShot::new().with_checksum_policy(ChecksumPolicy::Optional)`, and
  give it to `AisFragmentParser`, which then decodes such a sentence on
  both pulls. The parser has no checksum policy of its own, and a
  decoded message carries no checksum status (ADR-0023). See the
  `marlin-nmea-envelope` changelog.
- `AisFragmentParser::next_tagged_message` and `TaggedAisMessage`
  (re-exported from the crate root): a second pull that yields each
  message as a tagged message, with the TAG blocks of the lines that
  carried it. `TaggedAisMessage::message` is the `AisMessage`, and
  `tag_blocks()` reads the TAG blocks as one run, so `source()` and
  `unix_time()` give the `s:` and the `c:` of a message. A parser is
  driven by one of the two pulls: mixing them on one parser is not
  supported. `next_message` is unchanged: it yields no TAG block and
  ignores `g:`.
  - The pull reads lines, so it is there for a source that implements
    `LineSource`, which `OneShot`, `Streaming` and `Parser` do. A lone
    TAG block run yields nothing.
  - It assembles TAG block groups, the lines a `g:` field links. The
    lines of a group are held until its last line arrives, and each
    message of the group then comes with the TAG blocks of every line
    of it: a feed that sends `s:` and `c:` on the first line of a group
    alone gives them to a message whose later fragments carry `g:` and
    nothing else. A message of a group therefore comes after a message
    that arrived between the lines of that group.
  - A group is used whole or not at all, as NMEA 0183 4.10 (7.7) rules.
    The lines of a group that is discarded (by replacement, timeout,
    eviction or a line out of order) are not decoded: one
    `AisError::GroupDiscarded` carries the `DiscardedGroup` record with
    the lines the group held. A line whose `g:` field cannot be used is
    not decoded either and yields `AisError::Group` with the
    `EnvelopeGroupError`. There is no switch: `next_message` decodes
    every sentence as sent.
  - On a feed with no `g:` field the messages and the errors are those
    of `next_message`, in the same order.
- `AisError::Group` and `AisError::GroupDiscarded`, which only
  `next_tagged_message` yields. The record of a discarded group is
  boxed.
- `AisFragmentParser::with_group_assembler(inner, reassembler,
  group_assembler)` takes a configured `TagBlockGroupAssembler`, for
  the limits and the age limit of the groups; `new` and
  `with_reassembler` give a default one (`DEFAULT_MAX_OPEN_GROUPS`,
  `DEFAULT_MAX_GROUP_LINES`, no age limit). `group_assembler()` borrows
  it for its counts.
  `tick` advances its clock with the reassembler's, so one call times
  out a partial and an open group alike.
- Code that is generic over a `LineSource`, or over any
  `SentenceSource`, can call `AisFragmentParser::feed`. It was there
  only for a source that yields `RawSentence`, and every such source
  still has it.
- `AivdmHeader::tag_blocks`: the TAG block run that stood before the
  sentence, which `parse_aivdm_wrapper` fills in and `AivdmHeader::new`
  leaves empty. `AisReassembler::feed_fragment` keeps the run of each
  fragment with its message, and `ReassembledPayload::tag_blocks()`
  reads the TAG blocks of every fragment as one run, in the order fed:
  `unix_time()` is the `c:` of the last fragment that gave one, and
  `source()` reads an `s:` that only the first fragment carried. A
  caller that drives the reassembler itself no longer has to keep the
  TAG block of the completing sentence beside it. A discarded partial
  takes its TAG blocks with it. Two headers, or two payloads, that
  differ only in their TAG blocks no longer compare equal. What
  `AisFragmentParser::next_message` yields is unchanged.
- `ShipType`, `ShipCategory`, `HazardCategory` and `ShipSubtype`
  (re-exported from the crate root): the ship type of ITU-R M.1371-6
  Table 51. `ShipType::category()` gives one of 27 ship categories
  (what the ship is, or what it is engaged in), `hazard()` the hazard
  category X, Y, Z or OS where the code states one, `subtype()` one of
  24 ship subtypes (an ice breaker, a cruise ship, a container ship)
  where the code states one, and `code()` the Table 51 code.
  `ShipType::from_code` builds one from a code (ADR-0015).
- `TransmitPower` (`High`, `Low`; re-exported from the crate root) and
  the field `transmit_power` on `PositionReportA` and
  `PositionReportB`: the transmit power bit that edition 6 of ITU-R
  M.1371 takes from the spare bits of Types 1 to 3 and of Type 18. A
  station built to an earlier edition sends zero there and reads as
  `High`, whatever its power.
- `VdesCapabilities` (`AisOnly`, `Asm`, `AsmVdeTer`,
  `AsmVdeTerVdeSat`; re-exported from the crate root) and the field
  `StaticDataB24B::vdes_capabilities`: which parts of the VHF data
  exchange system a station declares it supports, in the last two bits
  of Type 24 Part B, which were spare before edition 6. A station
  built to an earlier edition reads as `AisOnly`.
- `ManufacturerId` (re-exported from the crate root) and the field
  `StaticDataB24B::manufacturer_id`: the 42-bit identification field of
  Type 24 Part B read as edition 4 of ITU-R M.1371 and later define it
  (Table 78 of edition 6). Its members are `mnemonic_code`
  (`FieldState<String>`, up to three characters, not available on
  all-padding), `unit_model_code` (`FieldState<u8>`, 1 to 15) and
  `unit_serial_number` (`FieldState<u32>`), the last two not available
  on 0. `vendor_id` is unchanged and reads the same bits as the seven
  characters of text a station of edition 2 or 3 sends. A Type 24 does
  not say which edition its station follows, so both readings are
  decoded every time and the crate does not judge between them: a
  station that sends `TRUEHDG` has the mnemonic code `TRU`, model code
  1 and serial number 295175, and one that sends `SMT`, 1 and 479239
  has the vendor ID `SMTE5@G` (ADR-0025).
- `AidToNavigationReport::label` (`FieldState<String>`): the text a
  Type 21 report asks to be shown in place of the name. Edition 6 of
  ITU-R M.1371 makes a name extension that starts with `@@@` a label;
  the field holds what follows the `@@@` and is not available
  otherwise.
- `TagBlocks`, `TagBlock`, `Line`, `EnvelopeError` and `SentenceSource`
  are re-exported from the crate root, beside `RawSentence` and the
  sentence sources. A crate that depends on `marlin-ais` alone can
  name the types of `RawSentence::tag_blocks` and of the line that the
  `next_line` of a source yields, match the error
  `AisError::Envelope` carries, and feed and pull a source.
- `LineSource` is re-exported from the crate root, beside
  `SentenceSource`: the trait that generic code bounds on to pull lines
  from a source. See the `marlin-nmea-envelope` changelog.
- `Grouping` and `EnvelopeGroupError` are re-exported from the crate
  root: what `grouping()` on `TagBlocks` and `TagBlock` returns for the
  `g:` field of a TAG block group. See the `marlin-nmea-envelope`
  changelog.
- `TagBlockGroupAssembler`, `Grouped`, `TagBlockGroup`, `DiscardedGroup`
  and `GroupDiscardCause` are re-exported from the crate root: the
  assembler of TAG block groups and what it returns.
  `AisFragmentParser::next_tagged_message` feeds one of its own; a
  caller that wants the groups themselves pulls lines from a source and
  feeds an assembler. See the `marlin-nmea-envelope` changelog.
- `DiscardedPartial` and `DiscardCause` (re-exported from the crate
  root): the record of a partial the reassembler discarded, with the
  `cause` (`Replaced`, `TimedOut`, `Evicted`, `OutOfOrder`), the
  `fragments` the partial held, and its `channel` and `sequential_id`.
  With the records, every fragment fed to `AisReassembler` is accounted
  for: fragments fed = completed + errored + discarded + held
  (ADR-0011).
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
  ship, no sequential id, no channel, no fill bits, no TAG block. A
  header with a fragment count above 1 needs `sequential_id` assigned,
  or the reassembler answers `AisError::MalformedWrapper`.
- `AisError::WrongMessageType { got }` and
  `AisError::WrongPartNumber { got }`, which a body decoder returns for
  a payload that is not its own. Each is `#[non_exhaustive]` on the
  variant, so a pattern on one ends in `..`. See Changed.
- `AisError::PayloadBelowFloor { msg_type, floor_bits, total_bits }`,
  which a body decoder returns for a payload below the floor of its
  message type. `msg_type` is the message type of the payload, so a
  caller counts such failures by message type without reading the
  payload again. It is `#[non_exhaustive]` on the variant, so a pattern
  on it ends in `..`. See Changed.
- `BitReader::skip` and `BitReader::position`. `skip(n)` moves the
  cursor `n` bits on and reads none of them, with no limit of 64 bits;
  for an `n` of 64 or less it leaves the reader where a `u(n)` leaves
  it. `position()` is the cursor, in bits from the start of the buffer.
  A read or a skip past the end moves the cursor as one before the end
  does, so the position can be above `total_bits` (ADR-0007).

### Fixed

- `BitReader::u` and `BitReader::i` no longer panic on a 64-bit read
  that starts at or past the end, in a build with overflow checks (a
  debug build): `BitReader::new(&[], 0).u(64)` panicked with "attempt
  to shift left with overflow" and now returns 0. A width above 64, which
  is clamped to 64, did the same. A build without overflow checks
  returned 0 already, and every other read is as it was.
- The docs of `BitReader::u` and `BitReader::remaining` put the end
  of a read at `total_bits` alone. A buffer that holds fewer bits than
  `total_bits` ends the read earlier, as the doc of `string` said, and
  `remaining()` does not see that end.
- The docs of `AisError::ReassemblyOutOfOrder` and the errors list of
  `AisReassembler` left out a test and an exception: a fragment whose
  fragment count differs from the partial's is out of order, and a
  first fragment never is.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.4.md`](../../docs/migration-0.4.md).

- Every floating-point field is an `f64`; it was an `f32` (ADR-0027):
  `speed_over_ground_kn` and `course_over_ground_deg` on
  `PositionReportA`, `PositionReportB` and `ExtendedPositionReportB`,
  `course_over_ground_deg` on `SarAircraftPositionReport`, `draught_m`
  on `StaticAndVoyageA`, and `RateOfTurn::DegPerMin`. A field sent in
  tenths holds the `f64` nearest its decimal: 12.3 kn widened from the
  `f32` was 12.300000190734863 and is now 12.3. The rate of turn is
  computed in `f64` and is not rounded, so it parts from the `f32`
  number at about the seventh digit. Code that names `f32` for one of
  these stops compiling.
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
- Four names take the spelling of ITU-R M.1371 (ADR-0020):
  `ManoeuvreIndicator` replaces `ManeuverIndicator`,
  `PositionReportA::special_manoeuvre` replaces `special_maneuver`,
  `NavStatus::RestrictedManoeuvrability` replaces
  `RestrictedManeuverability`, and `NavStatus::ConstrainedByDraught`
  replaces `ConstrainedByDraft`. The old names are removed. A search
  of the docs for an old name, or for "maneuver" or "draft", finds the
  new one and `draught_m`. What decodes to them is unchanged.
- The EPFD type is read against edition 6 of ITU-R M.1371, for every
  station. Codes 9, 12, 13 and 14 are values: `EpfdType::Bds`,
  `IntegratedPnt`, `InertialNavigation` and
  `TerrestrialRadioNavigation`. They were
  `Invalid(Undefined(RawCode(code)))`; codes 10 and 11 still are.
  `EpfdType::CombinedGnss` replaces `CombinedGpsGlonass` (code 3) and
  `EpfdType::Loran` replaces `LoranC` (code 4), as edition 6 widens
  both; the old names are removed. This is the `epfd` field of
  `StaticAndVoyageA`, `ExtendedPositionReportB`,
  `AidToNavigationReport` and `StaticDataB24B`.
- Navigational status 11 and 12 are values:
  `NavStatus::TowingAstern` and
  `NavStatus::PushingAheadOrTowingAlongside`. They were
  `Invalid(Undefined(RawCode(code)))`, as the reserved codes 9, 10 and
  13 still are; ITU-R M.1371 marks the two "regional use" and states
  their meaning, in edition 5 as in edition 6. A match on `NavStatus`
  with a wildcard arm now takes them there.
  `NavStatus::Underway` replaces `UnderwayUsingEngine` (code 0), which
  is removed: edition 6 gives the code as under way.
- Types 4, 11 and 27 no longer arrive as `AisMessageBody::Other`: they
  decode to `AisMessageBody::Type4`, `Type11` and `Type27` (see Added).
  An arm that read one of them out of `Other` no longer sees it, and
  the compiler does not say so: a wildcard arm now takes it. A payload
  below the floor of its message type, 168 bits for Types 4 and 11 and
  96 bits for Type 27, is `AisError::PayloadBelowFloor`. It gave an
  `Other` of that length. See
  [Types 4 and 11 are decoded](../../docs/migration-0.4.md#types-4-and-11-are-decoded)
  and [Type 27 is decoded](../../docs/migration-0.4.md#type-27-is-decoded).
- `AtonType::RaconOrMaton` replaces `Racon` (code 2) and
  `AtonType::FixedStructure` replaces `FixedStructureOffshore`
  (code 3), as edition 6 widens both; the old names are removed. What
  decodes to them is unchanged.
- `AtonType` is `#[non_exhaustive]`: a `match` on it outside the crate
  needs a wildcard arm. A Type 21 report still decodes to one of the 32
  variants, since Table 72 names every code of its 5-bit field. Table
  85 of edition 6 continues the table with codes 32 to 50 for the 7-bit
  field of Type 28, which the crate does not decode, and a later
  version can now name those codes without a breaking release.
- `AidToNavigationReport::name` is the 20-character name alone when the
  name extension starts with `@@@`, which is then the new `label`; the
  extension was joined to the name, `@@@` included. Before any other
  extension is appended, the `@` padding of a name shorter than 20
  characters is dropped: `NORTH CARDINAL` with the extension `LB1` is
  `NORTH CARDINALLB1`, where it was `NORTH CARDINAL@@@@@@LB1`. A name
  that fills its 20 characters joins as before.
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
- A streaming parser yields `AisError::Envelope` with
  `EnvelopeError::LineTooLong` for a sentence or a TAG block run longer
  than the maximum line length of its source, 4096 bytes unless set,
  and never with `BufferOverflow`, which is removed: a `Streaming`
  bounds the line, not its buffer, and keeps every byte it is fed.
  `Streaming::with_capacity(n)` is removed too. Build the source with
  `Streaming::new()`, or with `Streaming::new().with_max_line_len(n)`
  for another maximum. See the `marlin-nmea-envelope` changelog.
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
- `AisMessageBody::Other` and `StaticDataB::Reserved` are
  `#[non_exhaustive]` on the variant (ADR-0013), so a later version can
  add a field to one. Outside the crate a pattern that names every
  field needs `..`, as in
  `Other { msg_type, raw_payload, total_bits, .. }`, and neither can be
  built. An arm written `Other { .. }` is unchanged.
- `StaticDataB` is `#[non_exhaustive]`: part numbers 2 and 3 are
  reserved, and an edition that assigns one adds a variant. A `match`
  on it outside the crate needs a wildcard arm.

- A body decoder fails a payload of another message type.
  `decode_position_report_a`, `decode_static_and_voyage_a`,
  `decode_sar_aircraft_position_report`, `decode_position_report_b`,
  `decode_extended_position_report_b`,
  `decode_aid_to_navigation_report`, `decode_static_data_b`,
  `decode_static_data_b_24a` and `decode_static_data_b_24b` return the
  new `AisError::WrongMessageType { got }` for one, where `got` is the
  message type of the payload. Each read the bits of any payload that
  was long enough: `decode_position_report_b` on a Type 1 returned a
  `PositionReportB` made of its bits. `decode_position_report_a` takes
  Types 1, 2 and 3. The two part decoders of Type 24 also return the
  new `AisError::WrongPartNumber { got }` for a payload of the other
  part or of a reserved one; `decode_static_data_b` takes every part
  number.
  A payload with several faults reports the message type, then the part
  number, then its length. One too short to hold the message type is
  `PayloadTooShort`, and one too short to hold the part number is
  below its floor. `decode_message`, `decode` and `AisFragmentParser`
  pick the decoder by the message type and never return either
  variant.
- `StaticDataB::Reserved { part_code }` is `{ part_number }`: the field
  has the name ITU-R M.1371 gives it, which the new
  `AisError::WrongPartNumber` also uses. Its value is unchanged, 2 or 3.
  A search of the docs for `part_code` finds the field.
- A numeric cast of a `NavStatus`, an `EpfdType`, a
  `ManoeuvreIndicator` or a `PositioningStatus` gives the code of the
  variant, which is what `code()` returns (ADR-0031). It gave the
  position of the variant in the enum. Code that holds such a cast
  compiles as before and gets another number, for every variant of
  the last three and for `NavStatus::AisSartActive`:
  `EpfdType::Gps as u8` was 0 and is 1, `EpfdType::InternalGnss as u8`
  was 8 and is 15, `ManoeuvreIndicator::NoSpecial as u8` was 0 and is
  1, `PositioningStatus::ManualInput as u8` was 0 and is 61, and
  `NavStatus::AisSartActive as u8` was 9 and is 14. The cast of every
  other variant of `NavStatus` that 0.3 had, and of an `AtonType`, was
  its code already. `code()` returns what it did.
- `BitReader::string` stops at the end of the payload. It returns a
  character for each 6-bit group that starts before the end; it
  returned `chars` characters, with `@` for each group past the end.
  Over a 12-bit payload that holds `AB`, `string(4)` was `"AB@@"` and
  is `"AB"`. A group the end cuts is read with zeros for its missing
  bits, as it was. The end is `total_bits` or the end of the buffer,
  whichever comes first, and the cursor advances by `chars` × 6 bits,
  as it did. No count allocates more than the payload has characters:
  `string(usize::MAX)` panicked with a capacity overflow, and a smaller
  count that no allocation could meet aborted the process. `u`, `i`
  and `b` read zeros past the end as before (ADR-0007). No decoded
  message changes: a body decoder asks for no character past
  `total_bits`, and one given a buffer shorter than `total_bits`
  decodes what it did.
- A payload below the floor of its message type is
  `AisError::PayloadBelowFloor`, where it was `PayloadTooShort`. A
  pattern on `PayloadTooShort` no longer matches it, and the compiler
  does not say so. `PayloadTooShort` is left for a payload too short
  to hold the message type and the repeat indicator: under 6 bits at a
  body decoder, under 8 at `decode_message`, and an empty payload that
  declares fill bits at `armor::decode`. Its message is "payload too
  short to hold the message type and repeat indicator", where it was
  "payload too short for the chosen decoder". A Type 24 part decoder
  given a payload too short to hold the part number, under 40 bits,
  returns `PayloadBelowFloor` with its own floor. `AisError` is 24
  bytes on a 64-bit target, where it was 3 in 0.3.0. See
  [A payload below its floor names its message type](../../docs/migration-0.4.md#a-payload-below-its-floor-names-its-message-type).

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
