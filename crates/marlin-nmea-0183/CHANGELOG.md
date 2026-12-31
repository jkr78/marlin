# Changelog

All notable changes to `marlin-nmea-0183` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `ChecksumPolicy` is re-exported from the crate root, beside the
  sentence sources. A crate that depends on `marlin-nmea-0183` alone can
  build a source that yields a sentence with no checksum,
  `OneShot::new().with_checksum_policy(ChecksumPolicy::Optional)`, and
  give it to `Nmea0183Parser`, which then decodes such a sentence. The
  parser has no checksum policy of its own, and a typed message carries
  no checksum status; `Nmea0183Message::Unknown` hands back the
  `RawSentence`, whose `checksum_ok` says it (ADR-0023). See the
  `marlin-nmea-envelope` changelog.
- `TagBlocks`, `TagBlock`, `Line`, `EnvelopeError` and `SentenceSource`
  are re-exported from the crate root, beside `RawSentence` and the
  sentence sources. A crate that depends on `marlin-nmea-0183` alone can
  name the types of `RawSentence::tag_blocks` and of the line that the
  `next_line` of a source yields, match the error
  `Nmea0183Error::Envelope` carries, and feed and pull a source.
- `LineSource` is re-exported from the crate root, beside
  `SentenceSource`: the trait that generic code bounds on to pull lines
  from a source. See the `marlin-nmea-envelope` changelog.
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
- A one-shot parser decodes a sentence that several TAG blocks precede,
  where it yielded `Nmea0183Error::Envelope`. See the
  `marlin-nmea-envelope` changelog.
- `DecodeOptions` implements `PartialEq`, `Eq` and `Hash`, and
  `PsxnLayout`, `PsxnSlot` and `PrdidDialect` implement `Hash` beside
  the `PartialEq` and `Eq` they had. Two `DecodeOptions` are equal when
  their PSXN layout and their PRDID dialect are, and any of the four
  types can key a hashed collection.
- `decode_gga` takes a GGA of 13 fields, which was `NotEnoughFields`:
  a sentence that ends before the ID of the differential reference
  station. `dgps_station_id` is then `NotAvailable`. The standard
  writes a GGA with 14 fields, and gpsd's capture of a Saab R4 AIS
  transponder has 13 in every GGA, each with a checksum that verifies.
  The fields are read by position, so a GGA of 13 fields has an age
  and no station ID. A GGA of 12 fields or fewer fails as it did, and
  `NotEnoughFields` for a GGA has `expected: 13`. A floor of this crate
  follows what senders write, as a floor of `marlin-ais` does
  (ADR-0034); no other floor moves.

### Fixed

- The doc of the `FromStr` of `UtcTime` says that a decimal point with
  no digits after it reads as no fraction: `123519.` is 12:35:19.000,
  as the parser has read it since 0.3.0. The doc gave `hhmmss` and
  `hhmmss.fff` and left that form out. A number, a latitude and a
  longitude read the form the same way (`545.` is 545).

### Changed (BREAKING)

Migration guide: [`docs/migration-0.4.md`](../../docs/migration-0.4.md).

- Every floating-point field is an `f64` (ADR-0027). Thirty were `f32`:
  `hdop`, `altitude_m`, `geoid_separation_m` and `dgps_age_s` on
  `GgaData`; `course_true_deg`, `course_magnetic_deg`, `speed_kn` and
  `speed_kmh` on `VtgData`; `heading_true_deg` on `HdtData`;
  `heading_magnetic_deg`, `deviation_deg` and `variation_deg` on
  `HdgData`; `distance`, `bearing_deg`, `speed`, `course_deg`, `cpa` and
  `tcpa_min` on `TtmData`; `speed_kn`, `course_true_deg` and
  `magnetic_variation_deg` on `RmcData`; `roll_deg`, `pitch_deg` and
  `heave_m` on `PsxnData`; `pitch_deg`, `roll_deg` and `heading_deg` on
  `PrdidPitchRollHeading` and `PrdidRollPitchHeading`. A field holds the
  `f64` nearest the decimal in the sentence: a heading of 12.3 widened
  from the `f32` was 12.300000190734863 and is now 12.3, and a number
  keeps the digits an `f32` dropped after the seventh. A PSXN angle
  from radians or from a sine is computed in `f64` and is not rounded.
  From radians it parts from the `f32` number at about the seventh
  digit. From a sine it parts sooner near ±90°, where the arcsine is
  steep, and a sine within 3e-8 of ±1 is no longer read as ±1: a pitch
  sine of -0.99999999 gave a pitch of 90° and an invalid roll, and gives
  89.9919° and a roll. Code that names `f32` for one of these stops
  compiling.
- A streaming parser yields `Nmea0183Error::Envelope` for a sentence that
  never finishes, and keeps the sentence after it: a stream that starts
  inside a TAG block, or a truncated sentence, no longer costs later
  sentences. See the `marlin-nmea-envelope` changelog.
- A streaming parser yields `Nmea0183Error::Envelope` with
  `EnvelopeError::LineTooLong` for a sentence or a TAG block run longer
  than the maximum line length of its source, 4096 bytes unless set,
  and never with `BufferOverflow`, which is removed: a `Streaming`
  bounds the line, not its buffer, and keeps every byte it is fed.
  `Streaming::with_capacity(n)` is removed too. Build the source with
  `Streaming::new()`, or with `Streaming::new().with_max_line_len(n)`
  for another maximum. See the `marlin-nmea-envelope` changelog.
- A one-shot parser yields `Nmea0183Error::Envelope` for a frame with a
  truncated sentence and at most one TAG block, where it yielded
  nothing, and keeps the frame after it: a truncated sentence no longer
  costs the next one. See the `marlin-nmea-envelope` changelog.
- The sentence structs (`GgaData`, `RmcData`, `VtgData`, `HdtData`,
  `HdgData`, `GllData`, `TtmData`, `TllData`, `PsxnData`,
  `PrdidPitchRollHeading`, `PrdidRollPitchHeading`), `PsxnLayout`,
  `ParseUtcTimeError` and `ParseUtcDateError` are `#[non_exhaustive]`
  (ADR-0013), so a later version can add a field. Outside the crate a
  struct literal no longer compiles, with or without `..base`, and a
  pattern needs `..`; reading and assigning a field are unchanged. A
  `PsxnLayout` is parsed from its text form or starts from
  `PsxnLayout::default()`; the others are what a decoder or a parse
  returns. `Err(ParseUtcTimeError)` can no longer be written outside the
  crate; match `Err(ParseUtcTimeError { .. })`. `UtcTime` and `UtcDate`
  are unchanged.
- `PrdidData::Raw` and `Nmea0183DecodeError::NotEnoughFields` are
  `#[non_exhaustive]` on the variant (ADR-0013), so a later version can
  add a field to one. Outside the crate a pattern that names every
  field needs `..`, as in `PrdidData::Raw { fields, .. }`, and neither
  can be built: a test that compared a result with a `NotEnoughFields`
  it built uses `matches!`.
- Three fields end in the token of their unit, as ADR-0014 names
  numbers: `RmcData::speed_knots` and `VtgData::speed_knots` are
  `speed_kn`, and `TtmData::tcpa`, which is in minutes, is `tcpa_min`.
  Only the names change. The TTM `distance`, `speed` and `cpa` keep
  theirs: their unit is the one the sentence's `units` field gives.
- `PsxnLayout::raw_radians` is renamed `angles_in_degrees`, and says
  what the sensor sends in its direct roll and pitch data fields:
  radians, which the decoder converts, or degrees, which it takes as
  they are. The layout character `1` sets it, as before. For a layout
  with no sine-encoded data field the decoded numbers are unchanged.
- `PsxnData::roll_deg` and `pitch_deg` hold degrees under every layout.
  With the flag set, a layout that has a sine-encoded data field gave
  radians for the angle recovered from it, and now gives degrees: layout
  `q1` and a data field of `-0.5` decode to a pitch of 30, where they
  gave 0.5236.
  A sine-encoded roll beside a direct pitch took the cosine of the
  pitch as radians with the flag set; the pitch is degrees there and is
  now converted first, so the roll changes too.
- A sentence decoder takes a sentence of its own sentence type and no
  other. `decode_gga`, `decode_gll`, `decode_hdg`, `decode_hdt`,
  `decode_rmc`, `decode_tll`, `decode_ttm`, `decode_vtg`, `decode_psxn`,
  `decode_prdid`, `decode_prdid_pitch_roll_heading` and
  `decode_prdid_roll_pitch_heading` return the new
  `Nmea0183DecodeError::WrongSentenceType { expected, got }` for a
  sentence of another sentence type. Each read the fields of any
  sentence that had enough of them: `decode_hdt` on a GGA sentence
  returned its UTC time as the heading, in a value state. `decode_prdid`
  with `PrdidDialect::Unknown`, which never failed, fails for a sentence
  that is not PRDID. The sentence type is compared as `decode` matches
  it, so the talker and the start delimiter are not read; a sentence
  that has too few fields as well reports the sentence type. `decode`,
  `decode_with` and `Nmea0183Parser` pick the decoder by the sentence
  type and never return the variant, which is `#[non_exhaustive]`: a
  pattern on it ends in `..`. To decode a sentence that carries
  a standard layout under another address, set `sentence_type` on a
  clone of the sentence.
- A latitude or longitude is read only in the form the standard gives
  the field: two digits of degrees for a latitude and three for a
  longitude, two digits of minutes below 60, then an optional decimal
  point and a fraction of minutes of any number of digits (`ddmm[.mm]`,
  `dddmm[.mm]`), with no sign. Any other text is `Invalid(Unparsable)`
  in the `latitude_deg` or `longitude_deg` of GGA, GLL, RMC and TLL.
  The decoder read any numeric text, split it by arithmetic and checked
  only that the result was within 90° or 180°: `807.038,N` and
  `1131.000,E` (degrees with no leading zero), `7.5,E`, `+4807.038,N`
  and `4875.000,N` (75 minutes) were all values. Only the fixed width
  tells degrees and minutes from decimal degrees: `48.1173,N` read as 48
  minutes. Minutes of exactly 60, which a sender can write when its
  rounding carries, are invalid as well. `4807,N` and `4807.,N` stay
  values, and a negative magnitude stays invalid.
  A value can differ in its last place from the one 0.3 gave, since
  degrees and minutes are each read from their own digits: `4807.038,N` is 48.1173,
  where it was 48.11729999999999.
- The magnitude of a paired field is read only with no sign. A
  magnitude that starts with `-` or `+` is `Invalid(Unparsable)` in the
  `deviation_deg` and `variation_deg` of HDG and in the
  `magnetic_variation_deg` of RMC, as it is in a latitude or longitude.
  The decoder read the sign and then applied the letter, so with a
  minus both turned the value: `-3.1,W` was 3.1 and `-3.1,E` was -3.1.
  The standard gives the direction to the letter, and a magnitude with
  a minus beside it has two readings: `-3.1,W` is 3.1° west, or 3.1°
  east with both applied. A plus has one reading, and `+3.1,W` was
  -3.1; it is invalid all the same, since the standard never writes it
  and "no sign" is one rule. One sender is known to write a minus: the
  HDG of `signalk-to-nmea0183` before its fix of 2026-04-16 has a
  variation of 5.73° west as `-5.73,E`, which read as -5.73 and is now
  invalid. A field that is a number with no letter keeps its sign, and
  the next entry gives nine such fields a range that starts at 0.
- A heading, a course or a bearing is a value only from 0 to 360, and a
  deviation or a variation only with a magnitude up to 180 (ADR-0032).
  A number outside the range is `Invalid(Unparsable)`. Below 0 or above
  360 it is so in the `heading_true_deg` of HDT, the
  `heading_magnetic_deg` of HDG, the `course_true_deg` of RMC, the
  `course_true_deg` and `course_magnetic_deg` of VTG, the `bearing_deg`
  and `course_deg` of TTM and the `heading_deg` of both PRDID dialects.
  Above 180 it is so in the `deviation_deg` and `variation_deg` of HDG
  and the `magnetic_variation_deg` of RMC. The decoder checked the
  range of no angle but a latitude and a longitude: `999`, `720.0` and
  `-5` were headings, and `999.9,E` was a variation. The standard gives
  these fields no range, and the bound is the one of the quantity. A
  number beyond it can be a mark for "no data": a capture of a
  Caterpillar MS352 has `999.9000,E` as the variation of every RMC.
  Both ends are in the range. `360.0`, which a sender writes when it
  rounds 359.96, stays the value 360 and is not turned into 0, and
  `-0.0` stays a value. A TTM bearing or course has the same range
  whether it is true or relative. The pitch and roll of PRDID and PSXN
  take no bound.
- A number is a value only beside its defined field: the letter that
  the sentence definition fixes after it (ADR-0033). Seven numbers take
  the rule: the `heading_true_deg` of HDT with `T`; the
  `course_true_deg`, `course_magnetic_deg`, `speed_kn` and `speed_kmh`
  of VTG with `T`, `M`, `N` and `K`; the `altitude_m` and
  `geoid_separation_m` of GGA with `M`. Beside another letter the
  number is `Invalid(Undefined(RawCode(byte)))` with that letter, and
  beside an empty field or one of two or more bytes it is
  `Invalid(Unparsable)`. The decoder required these fields and never
  read them: `HEHDT,123.4,M` and `HEHDT,123.4,` gave a true heading of
  123.4, and a GGA altitude of `545.4,F` was 545.4 in `altitude_m`.
  With another letter the text has two readings, a true heading with a
  wrong letter or a magnetic heading in the wrong sentence, and feet
  are not meters. The letter is taken in either case and judged before
  the number. An empty number is `NotAvailable` whatever stands beside
  it, so `HEHDT,,T` and `GPVTG,,,,,,,,,N` decode as they did. Each
  letter qualifies the number before it alone: a VTG with `T` and `M`
  in each other's place has two invalid courses, and an altitude
  beside `F` is not converted. No sender is known to write another
  letter or a number with none: 59,201 lines of public logs and
  samples have neither, but for four lines of one log with spliced
  sentences. A sentence that ends before a defined field is
  `NotEnoughFields`, as before.
- The UTC time of a sentence is `utc_time` on all five that carry one.
  `utc` on `GgaData`, `GllData` and `RmcData` is renamed; `TtmData` and
  `TllData` had the name already. `date` on `RmcData` is `utc_date`
  beside it. The types and the values are unchanged, and there is no
  alias.

### Changed

- The message of `ParsePsxnLayoutError::TooManySlots` reads "PSXN layout
  string has more than 6 data fields", where it said "data slots".
- The message of `ParseUtcTimeError` reads "not a UTC time of the form
  hhmmss[.ss]", the form the docs of `UtcTime` give, where it said
  `hhmmss[.sss]`. The text that parses as a `UtcTime` does not change.

## [0.3.0] - 2026-10-09

### Added

- `UtcTime` and `UtcDate` implement `FromStr`, with the unit error types
  `ParseUtcTimeError` and `ParseUtcDateError`, so a caller can parse
  `hhmmss[.sss]` and `ddmmyy` text with the standard trait.
- Re-exports of `marlin_field::{FieldState, Invalid, Kind, RawCode}` at
  the crate root; the crate depends on `marlin-field` from 0.3.0.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.3.md`](../../docs/migration-0.3.md).

- Every field the wire can leave empty, or fill with text the decoder
  cannot read, is a `FieldState<T>` instead of `Option<T>`: an empty
  field is `NotAvailable` and unreadable text is `Invalid`, so one bad
  field no longer fails the sentence. `value()` is the one-line
  migration where `Option<T>` was read before. The two status fields
  that were bare enums, `GllData::status` and `RmcData::status`, and
  the bare `GgaData::fix_quality` follow the same rule: an empty status
  byte is `NotAvailable`, where it used to decode as the fabricated
  `DataStatus::Other(0)`. Per rule:
  - A number (`number` text, `UtcTime`, `UtcDate`): empty →
    `NotAvailable`; non-UTF-8, a parse failure or a range failure
    (coordinate beyond ±90°/±180°, UTC hour above 23, day 0) →
    `Invalid(Unparsable)`. 0183 numeric text has no wire integer, so
    no numeric invalid state carries a raw code.
    Only NMEA numeric text is a number: an optional sign, digits and a
    decimal point. `nan`, `inf` and exponent spellings, which Rust's
    float parser accepts and the previous `Option<f32>` fields let
    through as values, are `Invalid(Unparsable)`.
  - A one-byte letter code (`DataStatus`, `VtgMode`, `RmcNavStatus`,
    `TargetStatus`, `AngleReference`, `DistanceUnits`,
    `AcquisitionType`): empty, or absent from a short sentence →
    `NotAvailable`; an unnamed byte → `Invalid(Undefined(RawCode(byte)))`;
    two or more bytes → `Invalid(Unparsable)`. Reading only the first
    byte of a longer field is gone. Lowercase letters stay accepted.
  - The GGA fix quality is a digit code: an undefined number →
    `Invalid(Undefined(RawCode(n)))` with the digit, not the ASCII
    byte, as the raw code; a field of two or more bytes is now that
    invalid state instead of a sentence failure.
  - A paired field (latitude with `N`/`S`, longitude with `E`/`W`, HDG
    deviation and variation and RMC magnetic variation with `E`/`W`):
    both empty → `NotAvailable`; exactly one empty → `Invalid(Unparsable)`;
    a letter outside the pair → `Invalid(Undefined(RawCode(byte)))`.
  - TTM and TLL `name`: empty → `NotAvailable`; non-UTF-8 →
    `Invalid(Unparsable)`.
  - TTM and TLL `reference_target` is `FieldState<bool>`: empty or
    absent → `Value(false)`, never `NotAvailable`; `R`/`r` →
    `Value(true)`; another byte → `Invalid(Undefined(RawCode(byte)))`.
  - PSXN `id`, `token` and `heave_m` take their data field's state;
    the derived `roll_deg` and `pitch_deg` are `FieldState<f32>` too: a
    role no data field carries, or an empty data field →
    `NotAvailable`; an unreadable data field → `Invalid(Unparsable)`;
    a sine-encoded value no angle can produce, or gimbal lock →
    `Invalid(Unparsable)`; a sine-encoded roll whose pitch source is
    not a value takes the pitch's state. The two PRDID typed dialects'
    angles are `FieldState<f32>`.

  Exceptions and renames that come with the rule:
  - `Other(u8)` is removed from the seven letter-code enums and from
    `GgaFixQuality`; an unnamed byte or digit is the invalid field state
    with the byte or digit as its raw code. The enums stay
    `#[non_exhaustive]`.
  - `GgaFixQuality::Invalid` is renamed `NoFix`: the sender's own "no
    fix" is a value, and "invalid" now always means the decoder could
    not give the field a meaning.
  - `UtcTime` and `UtcDate` are parsed through their new `FromStr`
    impls (see Added).
- `Nmea0183DecodeError` keeps `NotEnoughFields` only. `InvalidNumber`,
  `OutOfRange`, `InvalidHemisphere`, `InvalidUtf8` and `InvalidUtcTime`
  are removed; each is now the invalid field state. `decode` on a known
  sentence type with enough fields never returns `Err`.
- `DecodeError` is renamed `Nmea0183DecodeError` and `PsxnLayoutParseError`
  is renamed `ParsePsxnLayoutError`. Every public error type in the
  workspace now carries its crate's prefix, with an operation word where a
  crate has more than one, and a value type's `FromStr` error follows the
  standard library's verb-object order, as `ParseUtcTimeError` and
  `ParseUtcDateError` already did (ADR-0010). The variants are unchanged
  and `Nmea0183Error` keeps its name.

## [0.2.0] - 2026-10-08

### Added

- Re-exports of `marlin_nmea_envelope::{OneShot, Parser, Streaming}`,
  beside the existing `RawSentence` re-export, so a caller needs no
  direct dependency on the envelope crate to build a source.

### Changed (BREAKING)

- The `Parser` source-mode enum is removed. `Nmea0183Parser<P>`
  now covers that case by wrapping `marlin_nmea_envelope::Parser`,
  which implements `SentenceSource` (ADR-0005). Replacements:
  `Parser::one_shot()` → `Nmea0183Parser::new(OneShot::new())`;
  `Parser::streaming()` → `Nmea0183Parser::new(Streaming::new())`;
  `Parser::streaming_with_capacity(n)` →
  `Nmea0183Parser::new(Streaming::with_capacity(n))`;
  `Parser::one_shot_with_options(o)` →
  `Nmea0183Parser::with_options(OneShot::new(), o)`;
  `Parser::streaming_with_options(o)` →
  `Nmea0183Parser::with_options(Streaming::new(), o)`. For a source
  mode chosen at runtime, pass `Parser::one_shot()` or
  `Parser::streaming()` from the envelope crate as the source.

### Fixed

- The Cargo description and the crate-level docs now list every
  decoded sentence. GLL, RMC, HDG, TTM, and TLL were missing.
- The README and the crate-level quickstart build `Nmea0183Parser`
  over a source, as the marlin-ais docs do, and show `Parser` for a
  source mode chosen at runtime and `with_options` for the
  proprietary-sentence settings. The README used to show only the
  per-sentence decoders. The crate docs' README link pointed back at
  the crate docs; it now points at the repository README.

## [0.1.4] - 2026-07-07

### Added

- Typed decoders for three radar/heading sentences, previously returned
  as `Unknown`: **HDG** (heading, deviation & variation — signed E/W
  corrections), **TTM** (tracked target message — the `$RATTM` radar
  form is standard TTM with the talker preserved), and **TLL** (target
  latitude/longitude). New coded-field enums `TargetStatus` (L/Q/T),
  `AngleReference` (T/R), `DistanceUnits` (K/N/S), and `AcquisitionType`
  (A/M/R), each with an `Other(u8)` fallback. TTM's NMEA-3.0 trailing
  fields (UTC time, acquisition type) are optional.

## [0.1.3] - 2026-07-07

No behavioral changes. Lockstep version bump with the workspace release that
extends `marlin-klv` with a tag-registry inspection API. Dropped the stale
hardcoded `html_root_url` doc attribute (docs.rs sets the root automatically).

## [0.1.2] - 2026-07-06

No behavioral changes. The version bump tracks the workspace release that
adds the new `marlin-klv` crate (MISB ST 0601 KLV encoder/decoder).

## [0.1.1] - 2026-05-08

### Added

- `RMC` decoder (`decode_rmc`, `RmcData`, re-exported types
  `RmcNavStatus`, `UtcDate`). Single-sentence carrier of UTC time,
  date, position, speed, course, and magnetic variation. Accepts
  pre-NMEA-2.3 (11 fields), NMEA-2.3+ with mode (12 fields), and
  NMEA-4.10+ with nav status (13 fields).
- `GLL` decoder (`decode_gll`, `GllData`). Position-only sentence
  with UTC time, validity status, and optional mode indicator
  (NMEA 2.3+).
- `DataStatus` shared validity-flag enum (`Active` / `Void` / `Other`)
  used by both RMC and GLL.
- `Nmea0183Message::Rmc` and `Nmea0183Message::Gll` variants on the
  top-level message enum. The dispatcher in `decode` / `decode_with`
  now routes `RMC` and `GLL` sentence types to typed variants instead
  of `Unknown`.

## [0.1.0] - 2026-04-28

### Added

- Initial release of `marlin-nmea-0183` — typed sans-I/O decoders for
  NMEA 0183 sentences, built on `marlin-nmea-envelope`
- `Nmea0183Message` non-exhaustive enum with an `Unknown(RawSentence)`
  variant for sentence types this crate does not yet decode
- `DecodeError` (non-exhaustive, `thiserror`-derived) reporting the
  failing field index on parse error
- Decoders for the v0.1 sentence set:
  - `GGA`: fix quality, satellites, HDOP, altitude, geoid, DGPS fields
  - `VTG`: pre-2.3 and 2.3+ forms; `VtgMode` covers every recognized
    mode indicator
  - `HDT`: true heading
  - `PSXN`: install-configured 6-slot layout (`PsxnLayout`, `PsxnSlot`)
    including the TSS sine-encoded roll/pitch variant; `FromStr` for
    legacy `"rphx1"` config strings
  - `PRDID`: two dialect structs (`PitchRollHeading`,
    `RollPitchHeading`) plus a strict-default `PrdidDialect::Unknown`
    that emits `PrdidData::Raw` rather than guessing
- `UtcTime` with millisecond resolution
- Latitude/longitude decoder (`ddmm.mmmm` + hemisphere → signed decimal
  degrees)
- `DecodeOptions` with `with_psxn_layout` and `with_prdid_dialect`
  builders; `decode` uses defaults, `decode_with` takes explicit options
- `Nmea0183Parser<P>` generic wrapper plus a runtime-dispatch `Parser`
  enum, mirroring the envelope crate's pattern
- `Nmea0183Error` unifies envelope and decode errors at the parser surface
- Per-sentence `decode_gga` / `decode_vtg` / `decode_hdt` / `decode_psxn`
  / `decode_prdid` functions exported as extension points
- Full rustdoc and README
