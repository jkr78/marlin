# Marlin — TODO

Open cards, new ones on top. Closed cards move to `ARCHIVE.md` in the
commit that closes them.

---

## New tasks

- [ ] Stop lenient iteration swallowing errors that are not MarlinError
  The default `for x in parser` discards every exception in all three
  iterators, whatever its type. Probed 2026-12-12: an auto-clock `AisParser`
  whose `time.monotonic_ns` raises loops forever and swallows
  `KeyboardInterrupt`, while `iter(strict=True)` raises it at once. Skip
  `MarlinError` only. One test holds it (AIS, the failing clock); the
  envelope and 0183 iterators have no other exception to reach. Document
  the rule on the `iter` stubs and in the README, which never state it.
  Lands before the unknown-variant card, which it makes visible. [py][ready]
- [ ] Raise RuntimeError for an unsupported variant in the Python bindings
  The bindings raise `ValueError` for a Rust variant they have no member
  for: the `unsupported_variant` helper and two inline copies, in
  `message_body_to_py` and where a `Nmea0183Message` becomes an object.
  `ValueError` says the caller passed a bad value, and callers write
  `except ValueError` around parsing, which hides a fault of the bindings.
  `RuntimeError` is the class for it. Change the helper, fold the two
  copies into it and update the README sentence. Changes the raised type,
  so it belongs in a breaking minor. Decided 2026-12-12. [py][ready]
- [ ] Stop non-error Python conversions fabricating a member
  Five conversions map an unknown `#[non_exhaustive]` variant to a stand-in,
  which the field-state converters refuse to do: `PsxnSlot` to `IGNORED`,
  `PrdidDialect` to `UNKNOWN`, `PrdidData` to an empty `Raw`, `AisVersion`
  to `FUTURE`, and the `AisMessage` tag to `"unknown"`. Raise the
  unsupported-variant error there too. Decide `AisVersion` first: `FUTURE`
  may be the right reading of an edition the bindings do not name. The two
  `repr` arms (`'x'`, `"Unknown"`) only render. [py][draft]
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
- [ ] Support TAG blocks alone and several TAG blocks per sentence
  NMEA 0183 4.10 (7.4.3) allows several TAG blocks before one sentence, and
  TAG blocks with no sentence, which a group (`g:`) may include. The
  envelope carries the last TAG block of a sentence (on a relayed sentence
  the relay's own) and skips the others. IEC 61162-450 ed. 1.1 is of two
  minds: 7.2.3.1 and Annex B take the last value of a one-value code across
  all TAG blocks, the note to 7.2.3.2 uses only the last TAG block; read
  edition 3.0 before deciding. A TAG block with no sentence is skipped and
  its content lost (`parse` answers `MissingStartDelimiter`). Needs an API
  decision, since `RawSentence::tag_block` holds one TAG block; easier
  after the non_exhaustive card. No capture has either form. [envelope][draft]
- [ ] Mark the growing public structs non_exhaustive
  `AisMessage` became `#[non_exhaustive]` on 2026-12-10 so the next common
  field is not a breaking change. `RawSentence`, `TagBlock`, `St0601` and the
  AIS and 0183 message structs are not, so every future field (each new
  KLV tag, a second TAG block) is another breaking release. Marking them
  costs callers the struct literal and any pattern that names every field,
  so the types with no constructor need one first: `RawSentence`,
  `TagBlock` and the message structs. `St0601` has `St0601::new`. Breaking;
  once done, the ST 0601 tag card and the card for several TAG blocks
  become additive. [crates][draft]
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
- [ ] Decide whether a repeated fragment should discard its partial
  A continuation fragment whose number was already taken (fragment 2
  again while 3 is expected) discards the partial in
  `AisReassembler::append_to_partial`, although ignoring it would let the
  message complete. A feed that merges two stations repeats fragments.
  Changes behaviour; measure first with the `OutOfOrder` discard records.
  Found while grilling the discard records. While there: the lookup is
  `position`, `get`, `get_mut` with three identical fallbacks, only to
  satisfy `clippy::indexing_slicing`; one `iter_mut` reshaping does it.
  [ais][draft]
- [ ] Track the bindings lockfile so wheels resolve like a local build
  `bindings/python/Cargo.lock` is ignored, so every wheel and the sdist
  resolve PyO3 and the rest fresh (it cost a build during the 0.3.0 release;
  the cause was rustc). They are release artifacts: CI leaves `cargo-fuzz`
  unpinned because it is not one, and the workspace lockfile is tracked.
  Tracking it changes the policy stated in the bindings `.gitignore`, so
  decide before the next release. [py][draft]
- [ ] Raise for an unknown error variant in every Python converter
  The Rust error enums are `#[non_exhaustive]`, so every binding converter has
  a fallback arm. `EnvelopeError` and `KlvDecodeError` map it to `variant =
  "other"`; `AisError` and `Nmea0183Error` to a plain `AisError` or
  `DecodeError`; `Nmea0183DecodeError` is never matched. `KlvEncodeError`
  raises the unsupported-variant `ValueError`, as a binding bug. Decided
  2026-12-10: raise everywhere. Scoped 2026-12-12: all five converters, and
  an unknown envelope variant inside `AisError::Envelope` raises bare. Drop
  `"other"` from the `KlvError` stub, the one place that lists it, and make
  `EnvelopeError.variant` a `Literal`. No test can build an unknown variant.
  Unreachable from a published pair. After the lenient card. [py][ready]
- [ ] Align unit suffixes on numeric field names across the three crates
  AIS mixes `latitude_deg` with `speed_over_ground` and `true_heading`;
  KLV spells the unit out (`_degrees`, `_meters`, `_mps`); 0183 has its
  own mix. One convention, applied everywhere, is a public rename of
  most numeric fields, so it only makes sense inside a breaking release.
  0.3.0 already changes every field's type for the field-state work and
  is the natural moment. Decided 2026-10-08: an optional passenger, not
  a gate. It needs its own design round and lands in 0.3.0 only if ready
  before release prep starts; otherwise the next breaking minor. Missed
  0.3.0: the design round had not started when release prep began on
  2026-10-09, so it waits for the next breaking minor. [workspace][draft]
- [ ] Decide what a duplicated tag in one ST 0601 local set decodes to
  `marlin_klv::decode` lets a later occurrence of a typed tag silently
  overwrite an earlier one, so a set with two Tag 13 items yields the
  second with no trace of the first. May not need fixing: ST 0601 gives
  no rule to cite, no captured stream has shown a duplicate, and the
  decode loop is rewritten for 0.3.0 anyway. Re-check the standard
  before choosing between last-wins, first-wins and the invalid field
  state. Decided 2026-10-08: an optional passenger for 0.3.0, not a gate.
  Half settled 2026-10-08 with the field-state decode loop: a wrong-length
  occurrence never overwrites the state an earlier occurrence gave the
  field, so re-encoding a decoded set re-decodes equal. Still open: two
  readable occurrences, where the later one wins with no trace of the
  first. Missed 0.3.0: still open when release prep began on 2026-10-09;
  the remaining half, if it changes the decode, waits for the next
  breaking minor. [marlin-klv][draft]
- [ ] Give AIS ship type a typed representation of Table 53
  `ship_type` on Types 5, 19 and 24B is a raw `u8` with 0 as not
  available; the field-state design keeps every other code, Table 53's
  regional (100-199) and future-reserved (200-255) ranges included, as a
  value because the crate claims no knowledge of the table. That leaves
  one asymmetry: reserved codes on every enum field are the invalid
  state, on `ship_type` they are values. A `ShipType` type dissolves it.
  Table 53 is structured, not flat: the first digit is a vessel category
  (wing-in-ground, fishing, towing, high-speed craft, passenger, cargo,
  tanker, other, ...) and for several categories the second digit is a
  hazardous-cargo class, so the honest shape is probably a category enum
  plus a cargo-class enum, not 250 variants; it needs its own short
  design round. Timing: 0.3.0 is already breaking, so landing it there
  spares consumers a second break, but it is an optional passenger, not
  a gate (decided 2026-10-08): it ships in 0.3.0 only if its design round
  finishes before release prep starts. May not be needed: the doc comment
  says most callers use their own lookup, and nexus re-derives only code
  0, which the not-available state now covers. Re-check that before
  building. Missed 0.3.0: the design round had not started when release
  prep began on 2026-10-09, so it waits for the next breaking minor.
  [marlin-ais][draft]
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
  pattern-match blind.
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
