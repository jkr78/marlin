# Marlin — TODO

Open cards, new ones on top. Closed cards move to `ARCHIVE.md` in the
commit that closes them.

---

## New tasks

- [ ] Decide how the typed parsers carry TAG block group parameters
  `AisFragmentParser` and `Nmea0183Parser` pull sentences, never lines,
  so they see no lone TAG block run and cannot use
  `TagBlockGroupAssembler`. A decoded AIS message from a grouped feed
  has no `s:` and no `c:` of its group unless the caller drives a
  source, the assembler and `AisReassembler` itself. Decide how a typed
  parser yields a message with the parameters of its group. The card on
  keying reassembly on the TAG block source bears on it: a group is
  what gives a later fragment its source. [ais][draft]
- [ ] Type KlvError.variant as a Literal in the Python stub
  `KlvError.variant` is `str`, and the nine decode strings are listed
  only in the class docstring, once in the stub and once in the binding.
  `EnvelopeError.variant` is a `Literal`, which a type checker holds.
  Type the base as a `Literal` of the twelve (nine for decode, two for
  encode, and `"not_a_key"` for `KlvSplitError`, whose other two share
  their names with decode's) and keep the narrowing on the two
  subclasses. The docstring list stays: `help()` reads only the runtime
  docstring and shows no type.
  It changes the public stub's type, so it needs a changelog entry.
  [py][draft]
- [ ] Lint the bindings for omitted variants on nightly
  A Rust enum that gains a variant leaves the bindings with an
  unsupported variant, found only when a message carries it. The nightly
  lint `non_exhaustive_omitted_patterns` reports a match that leaves a
  variant to its wildcard, and reports nothing in the bindings since
  2026-12-13. Run it in CI and as a `just` recipe, so the build fails
  first. The lint is unstable. Run by hand on 2026-12-13 with `RUSTFLAGS`
  `-Zcrate-attr=feature(non_exhaustive_omitted_patterns_lint)` and
  `-Wnon_exhaustive_omitted_patterns`; a removed arm made it fire.
  [py][draft]
- [ ] Decide whether reassembly keys on the TAG block source
  `AisReassembler` keys a partial on `(channel, sequential_id)`. Each
  receiver assigns its own sequential ids, so a feed that interleaves the
  fragments of two receivers can put two messages on one key: the second
  first fragment replaces the first partial, and a continuation of the
  first message is then appended to the second. `TagBlock::source()`
  already reads `s:`. Options: add the source to the key, or leave
  splitting by source to the caller, which the docs ask for today.
  Affects nexus, which feeds an aggregate of many receivers through one
  reassembler. [ais][draft]
- [ ] Hold the Python stub docstrings to the runtime ones
  A class has two hand-written docstrings: the `#[pyclass]` doc comment
  that `help()` shows, and the one in the `.pyi` that an editor shows.
  Measured 2026-12-13 over the 71 public classes: none identical, 30
  worded differently, 37 documented at runtime with none in the stub,
  and 4 with none at all (`MarlinError`, `AisError`, `ReassemblyError`,
  `EnvelopeError`). A test holds the eleven variant classes equal since
  0.4.0. Decide the source first: generate the stub text from the
  runtime, or hold the two equal by a test. May not need doing where a
  stub is short on purpose; the four error classes need a docstring
  either way. [py][draft]
- [ ] Move marlin-ais from ITU-R M.1371-5 to edition 6
  The crate decodes and cites edition 5; edition 6 (02/2026) replaces
  it. Known differences in fields the crate decodes: EPFD 9 is BDS and
  12 to 14 are assigned (the invalid state today); the table and annex
  numbers of every citation have moved. The ship type and the AIS
  version indicator moved on their own. First step: read each decoded
  message (Types 1 to 3, 5, 9, 18, 19, 21, 24) against edition 6 and
  list what differs. A code that turns from invalid to a value changes
  behaviour, so this wants a breaking minor: 0.4.0 if ready before
  release prep, else the next. [marlin-ais][draft]
- [x] Let the caller choose the AIS payload length policy **DONE 2026-12-09**
  Every typed decoder rejected a payload below its floor and ignored bits
  past its layout with no signal. On 50 M production messages this lost
  Type 18 positions one armor character short (about 4 per million) and
  hid Type 5 and "Type 27" payloads of the wrong length, some of them
  garbage (about 2.5 per million). Landed as ADR-0020: a
  `floor..=ceiling` layout per type, `AisDecodeOptions` with
  `ShortPayload::{Reject, Pad { max_bits }}` and
  `LongPayload::{Accept, Reject}` (defaults unchanged), and
  `AisMessage::corrections` filled under every policy. Python:
  `AisParser.one_shot/streaming(options=...)` and
  `AisMessage.corrections`. [ais][py]
- [x] Name the message type and bit counts in AIS length errors **DONE 2026-12-09**
  A consumer that logs decode failures at production volume saw only
  "payload too short for the chosen decoder" and had to parse the
  sentence again to learn the type and the shortfall. The dispatcher now
  fails with `AisError::PayloadBelowFloor { msg_type, floor_bits,
  total_bits }` and `PayloadAboveCeiling { msg_type, ceiling_bits,
  total_bits }`; `PayloadTooShort` is left for a payload with no type to
  name (ADR-0020). Python: `AisError.variant`, `msg_type`, `total_bits`,
  `floor_bits` and `ceiling_bits`. [ais][py]
- [ ] Mark the field states in padded AIS bits not available
  Under `ShortPayload::Pad` a field that lies in the appended zero bits
  decodes from zeros (ADR-0020): with a 6-bit pad, the low bits of the
  Type 27 course over ground and the last text character of Type 5 and
  Type 24 Part A. Each decoder would need a bit-range check per field
  against the received length, as Type 5 already does for `dte`. May not
  be needed: the `PaddedShort` correction names the padded span, and a
  6-bit pad changes a numeric field only on Type 27. [ais][draft]
- [ ] Say why an AIS payload decoded to Other
  `AisMessageBody::Other` holds both a message type the crate does not
  decode and a reserved Type 24 part code (2 or 3). A caller tells them
  apart by `msg_type == 24` today. A reason in the corrections style does
  not fit: `Other` has no layout, so nothing was corrected. A `reason`
  field on the variant is a breaking change to a struct variant, so it
  waits for the next breaking minor if a consumer asks. [ais][draft]
  [marlin-ais][draft]
- [ ] Settle American or British spelling in identifiers
  marlin-ais has `draught_m` next to `NavStatus::ConstrainedByDraft`.
  `DistanceUnits::Kilometers`, `special_maneuver` and `ManeuverIndicator`
  are American while their docs say "kilometres" and "manoeuvre". Pick
  one spelling for identifiers and rename the others. KLV's
  `frame_center_*` follows MISB's own tag name and stays. Renaming a
  field or a variant is breaking, so it belongs in a breaking minor.
  [crates][draft]
- [ ] Make the Python repr labels match the field names
  A binding class's `__repr__` labels its values with names that match
  neither the fields nor each other: `lat`, `lon` and `sog` in the AIS
  position reports, `sog_kn` and `cog_true` in `Rmc`, `course_true` in
  `Vtg`, `heading_magnetic` in `Hdg`, `roll` and `pitch` in `Psxn`, while
  `Hdt` prints `heading_true_deg`. Label each value with its field name,
  as ADR-0014 names them. Changes text a caller may log or compare, so
  it is a Changed entry. [py][draft]
- [ ] Replace lint allows with expect and a reason
  A lint is suppressed with `#[allow(...)]` and a comment for the reason,
  104 times in `crates/` and 28 in the Python bindings (2026-12-12).
  `#[expect(..., reason = "...")]` warns once the suppression is no longer
  needed and keeps the reason in the attribute; it is stable since Rust
  1.81 and the MSRV is 1.82. Move each allow whose lint fires in every
  build. One that fires only under some `cfg` or feature stays an allow,
  since an unfulfilled expect is a warning there. No behaviour changes.
  [crates][draft]
- [ ] Remember how far Streaming scanned an unfinished attempt
  `Streaming::next_sentence` scans an unfinished sentence or TAG block from
  its first byte on every pull, so the work is quadratic in the attempt's
  length when the bytes arrive in small feeds. Measured 2026-12-12 with
  64 KiB of one unfinished sentence and a pull after each feed: 1.2 s in
  1-byte feeds, 81 ms in 16-byte feeds, 1.3 ms in 1 KiB feeds. A sender
  that trickles bytes can make a reader that pulls per read spend that. A
  line end closes the attempt, so the cost grows with the bytes between
  line ends, and a feed whose line ends are a sentence apart is not
  affected. Not new in 0.4. Fix: keep the scan position with the attempt
  and resume from it. [envelope][ready]
- [ ] Queue BufferOverflow only when unconsumed bytes are dropped
  `Streaming::feed` queues `BufferOverflow` whenever the buffer and the new
  bytes exceed the maximum, also when every byte it then drops was already
  consumed: the cursor had not passed half the maximum, so nothing was
  compacted first. No sentence is lost, yet the caller gets an error its
  doc calls a data-quality signal. Seen 2026-12-11 with feeds of about half
  the maximum: 7 errors over 30,000 good sentences of 40 bytes with their
  CRLF, fed in 32,768-byte chunks at the default 64 KiB. In 0.3.0 too. Fix:
  compact before the overflow path, and queue the error only when
  unconsumed bytes go. No test feeds an overflow with consumed bytes in
  the buffer: write them with the fix. [envelope][ready]
- [ ] Build the lib crates for a target without std in CI
  Four of the five lib crates declare `#![no_std]` and do not build without
  std (`thumbv7em-none-eabihf`, 2026-12-10; `marlin-field` builds). Two
  causes: `thiserror` is pulled with its default `std` feature, and
  marlin-nmea-0183 calls `f64::trunc`, which resolves only while std is
  linked. With `default-features = false` on `thiserror` the envelope, ais
  and klv crates build. Fix both, then build that target in `just ci` and
  CI. All five build for `wasm32-unknown-unknown`. [ci][ready]
- [ ] Run the fuzz-release targets in parallel
  `just fuzz-release` runs the eight targets one after another, eight hours of
  wall time, though each needs one CPU-hour. The 0.3.0 run and the run of
  2026-12-10 were started side by side by hand. [ci][draft]
- [ ] Add a checksum policy to the envelope Parser
  The parser is strict. Legacy devices send `*00` for "checksum disabled" or
  omit the checksum. Decided 2026-10-07: the knob lives on
  `marlin_nmea_envelope::Parser` only, strict by default; a relaxed parser
  yields a mismatching or unverifiable sentence as `Ok(RawSentence)` with
  `checksum_ok = false`. The typed crates never re-check and carry no knob;
  KLV `decode` never gets one. Still to pick: whether `*00` reads as
  unverified only under the relaxed policy or always; and whether strict
  rejects what NMEA 0183 4.10 calls an error and the envelope accepts: a
  TAG block checksum mismatch (7.5, ADR-0006) and a second `s:` in one TAG
  block (7.9.6). Matters at TCMS integration. [envelope][ready]
- [ ] Add golden fixtures from real AIS feeds
  Today's AIS vectors are synthetic or gpsd's. Wanted: at least five real
  captures per message type, the source of each documented, and a check of
  latitude and longitude signs and the 27- and 28-bit signed edge cases. A
  Kystverket open-feed capture of 2026-10-02 is kept outside the repo (203 s,
  9 047 lines, 174 single-sentence Type 21, no Type 9; NLOD licence,
  attribution required), and live captures of 2026-12-09 exist. [ais][ready]
- [ ] Validate the PSXN decoder against a live capture
  The decoder matches the legacy Python semantics and has never been checked
  against a live Seapath or MRU feed. Candidates: `$PSXN,10` with known roll,
  pitch and heave; the `$PSXN,11` quality-0 variant; a TCMS source that uses
  an `sqh` layout. [nmea-0183][blocked:no capture]
- [ ] Validate the PRDID dialects against live captures
  The two dialect orderings come from public integration guides and a reading
  of the TSS and Teledyne conventions. Each needs a live sample from its
  hardware; the crate docs tell users to verify before production use.
  [nmea-0183][blocked:no capture]
- [ ] Add golden fixtures from real NMEA 0183 receivers
  The 0183 fixtures are synthetic. Wanted: at least five real captures per
  sentence type, the source of each documented in the fixtures README.
  [nmea-0183][blocked:no capture]
- [ ] Decode GSA, GSV, ZDA, DBT and MWV in marlin-nmea-0183
  Common sentences the crate yields as `Unknown`. No consumer needs them yet.
  [nmea-0183][draft]
- [ ] Track the bindings lockfile so wheels resolve like a local build
  `bindings/python/Cargo.lock` is ignored, so every wheel and the sdist
  resolve PyO3 and the rest fresh (it cost a build during the 0.3.0 release;
  the cause was rustc). They are release artifacts: CI leaves `cargo-fuzz`
  unpinned because it is not one, and the workspace lockfile is tracked.
  Tracking it changes the policy stated in the bindings `.gitignore`, so
  decide before the next release. [py][draft]
- [ ] Compile-test the crate README examples
  No crate README is doctested, so an example can drift from the API without
  CI noticing. Tried 2026-12-10: `#[cfg(doctest)] #[doc =
  include_str!("../README.md")] struct ReadmeDoctests;` in each `lib.rs`
  compiles them. The five real examples pass; the four illustrative blocks
  (runtime source mode in envelope, nmea-0183 and ais, and the nmea-0183
  extension sketch) use undefined names and need an `ignore` fence.
  [docs][ready]
- [ ] Settle what "wrapper" means in the Python bindings
  The word appears 14 times in `bindings/python/src/` with two meanings. The
  four module headers ("Python wrappers for `marlin-ais`", and the same in
  `nmea.rs`, `envelope.rs`, `klv.rs`) mean binding classes, and `GLOSSARY.md`
  lists "wrapper class" as a term to avoid for that. Elsewhere "the
  `AisMessage` wrapper" means the outer message that holds a body; the
  `marlin.dataclasses` docstring and `tests/unit/test_dataclasses.py` use it
  that way too, and the glossary has no term for it. Decide the term for the
  outer message first (keep "wrapper" with a glossary entry, or pick another),
  then reword. Only the four module headers are clear misuses today, so this
  may need no more than those four lines. Found during the py-field-once review
  review. [docs][draft]
- [ ] Give the parser iterator classes one name in stubs and runtime
  The public stubs declare `_AisIterator`, `_NmeaIterator` and
  `_EnvelopeIterator` as what `__iter__` returns. At runtime the classes are
  `PyAisIterator`, `PyNmeaIterator` and `PyEnvelopeIterator`: the `#[pyclass]`
  attributes set no Python name. The stub names are absent at runtime, so
  nothing checks them. Fix: `#[pyclass(name = ...)]` on the three, stubs
  matched to it. [py][ready]
- [ ] Give the supported sentence and message lists one source
  The NMEA sentence list (GGA, GLL, HDG, HDT, RMC, TLL, TTM, VTG, PSXN, PRDID)
  is written out by hand in about twelve places and the AIS type list in about
  six: root, crate, and Python READMEs, `GUIDE.md`, crate-level rustdoc, Cargo
  descriptions, Python docstrings, this file. An earlier fix existed because GLL,
  RMC, HDG, TTM, and TLL had drifted out of most of them. Pick one home per list
  (the crate README table is the likely one), have the others link to it or
  name only the count, and decide whether a CI check should compare the list
  against the `Nmea0183Message` / `AisMessageBody` variants. Needs a short
  design pass first: Cargo descriptions and docstrings cannot link. Raised by
  a Standards review. [docs][draft]
- [ ] Unify the marlin-ais test payload builders on one style
  `message.rs` routing tests mix named `build_typeN(mmsi)` helpers (Types 1/2/3,
  5, 18, 24) with inline `w.u(64, 0)` padding (Types 19 and 9).
  `build_min_payload(msg_type, mmsi, total_bits)` landed with the Type 9/21 feature and the
  Type 21 routing tests use it; the other eight builders still need converting
  to it. The decoder modules are done: the field-state migration (2026-10-08)
  moved `build_pra`, `build_prb`, `build_t19`, `build_type5` and `build_part_b`
  to the `Fields` struct + `Default` + struct-update form that
  `sar_aircraft_position_report.rs` (Type 9) and `aid_to_navigation_report.rs`
  (Type 21) use (each test names only what it varies, no allow needed). What
  remains is the `message.rs` routing builders, `build_with_repeat_indicator`
  (2026-12-10) included. Raised by a Standards review.
  [ais][ready]
- [ ] Decode AIS Types 4 and 27, and binary Types 6 and 8
  Still routed to `Other`. Types 4 and 27 did not appear in the 2026-09-22
  Kystverket capture; Types 6 and 8 (78 messages there) have no consumer use yet.
  Before adding the binding classes, read the archived card "Generate each
  binding class from one field list".
- [ ] Decode radar sentences OSD, RSD, TTD, TLB in marlin-nmea-0183
  OSD would let an ARPA consumer take own-ship data from the radar instead of
  configuration. Follow-up to the HDG/TTM/TLL decoders.
- [ ] Track ITU-R M.1371-6 changes: Message 28, Message 9 rename, Table 72
  M.1371-6 (02/2026) adds the single-slot AtoN report (Message 28), renames
  Message 9 to "Standard aircraft station in the maritime mobile service position
  report", and renumbers the AtoN type table to Table 72 (code 2 "RACON or
  MatoN"). The crate targets M.1371-5; revisit when a consumer needs -6 semantics.
- [ ] Run every fuzz target in the CI fuzz-smoke job
  `.github/workflows/ci.yml` runs only `just fuzz envelope 30`, one of eight
  targets; the justfile says `fuzz-smoke-all` is roughly what CI does, which
  it is not. Run `just fuzz-smoke-all` in the nightly job (four minutes), or a
  matrix of the eight. [ci][ready]
- [ ] Expand marlin-klv ST 0601 tag coverage beyond the initial 20 scaled tags
  ST 0601 defines many more tags than the initial release covers. Add
  one struct field in `st0601.rs` plus one `scaled_tags!` entry in
  `tags.rs` per tag; verify each formula against the standard, don't
  pattern-match blind. A new field is additive: `St0601` is
  `#[non_exhaustive]` from 0.4.0.
- [ ] Add ST 1201 IMAPB float scaling to marlin-klv
  `scale.rs` implements only ST 0601 legacy linear scaling today (its
  module doc says so explicitly: "NOT ST 1201 IMAPB — those are newer
  tags, out of scope"). Needed once IMAPB-encoded tags show up in real
  streams.
- [ ] Support additional MISB local sets (ST 0903 VMTI, ST 0102 security)
  marlin-klv implements only ST 0601 (UAS Datalink LS) today. VMTI
  (target tracks) and the 0102 security metadata LS are common
  companions in real KLV streams.
- [ ] Real-data KLV golden captures (>=5 samples) for marlin-klv
  Same gap as the NMEA/AIS fixtures: today's KLV test vectors are
  synthetic. Need >=5 real ST 0601 streams from actual UAS datalink
  hardware/software, source documented per sample.
