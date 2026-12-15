# Marlin — TODO

Open cards, new ones on top. Closed cards move to `ARCHIVE.md` in the
commit that closes them.

---

## New tasks

- [ ] Bound the unfinished attempt, not the streaming buffer
  `Streaming`'s maximum bounds the buffer, so a feed larger than it loses
  its own front: `feed(whole_file)` keeps the last `max_size` bytes, and
  lenient iteration in Python skips the one `BufferOverflow`. What a long
  stream yields depends on how it is split. The usual shape for a line
  protocol caps the line, as tokio-util's `LinesCodec` does with a
  maximum length: `feed` keeps every byte, and an attempt past the limit
  yields one error and is skipped. Decide before 0.4.0 ships, since it
  changes what `max_size` means: the bound for a caller that never
  pulls, the error's name, and whether it carries a count of the bytes
  given up. [envelope][draft]
- [ ] Reset the streaming buffer when every byte is consumed
  `Streaming::feed` compacts once the cursor passes half the maximum, or
  when a feed needs the room. A caller that pulls after every feed
  leaves little unconsumed, yet the buffer grows to about half the
  maximum before the first compaction: some 32 KiB walked where the
  4 KiB first allocation would do. Clearing the buffer at the start of a
  feed when the cursor stands at its end costs no copy. The gain is a
  guess, since the crate has no benchmark: measure first.
  [envelope][draft]
- [ ] Type Prdid.variant as a Literal in the Python stub and mirror
  `marlin.nmea.Prdid.variant` holds one of three strings (`"raw"`,
  `"pitch_roll_heading"`, `"roll_pitch_heading"`) and is typed `str`,
  in the stub and in the `Prdid` of `marlin.dataclasses`. A type checker
  holds nothing about it, where it holds the `variant` of every error
  class. Decide whether the two share one alias, as `Kind` is shared,
  and what holds the strings to the binding: the test of the error
  classes reads annotated attributes and this one is a property. It
  changes a public type, so it needs a changelog entry. [py][draft]
- [ ] Raise KLV decode failures as a KlvDecodeError class
  `marlin.klv.decode` and `precision_timestamp_us` raise `KlvError`, the
  base class of `KlvEncodeError` and `KlvSplitError`. So the stub types
  `KlvError.variant` as the strings of all three, and a `match` over a
  caught decode failure is exhaustive only with arms for strings that
  `decode` never raises. A `KlvDecodeError(KlvError)` would carry the
  strings of `decode` alone and take the Rust enum's name; `except
  KlvError` would still catch all three. ADR-0010 keeps the name
  `KlvError` for a decode failure and weighs no typing, so its sentence
  changes with this. [py][draft]
- [ ] Give the Python message classes equality
  A message class is frozen and has no `==`, so two decoded messages
  that hold the same values compare unequal, by identity:
  `Gga(b"GP") == Gga(b"GP")` is `False`. A caller compares the dataclass
  mirrors instead. `Unknown`, `Dimensions`, `Eta`, `UtcTime` and the
  envelope classes do compare by value. Decide first whether a message
  is hashable too: its fields hold floats, and some hold a nested
  class. [py][draft]
- [ ] Decide how an f32 field reads in Python
  A Rust `f32` field reaches Python widened to a double, so a decoded
  12.3 kn reads `12.300000190734863`: `== 12.3` is false, and every
  repr and JSON dump carries the digits. Measured 2026-12-15 on
  `speed_over_ground_kn`. Either convert through the shortest decimal
  that names the `f32`, which gives `12.3`, or leave it as numpy does
  for a `float32`. May not need doing: the value is exact for the `f32`
  the decoder holds, and a caller who compares floats uses a tolerance.
  [py][draft]
- [ ] Make the Python examples report checksum failures truthfully
  `examples/live_ais_dashboard.py` says its envelope parser counts
  checksum failures. It iterates leniently, which skips each failure,
  so its `bad` count never leaves 0. `parse_log_file.py` and
  `parse_stdin.py` print "BAD" when `checksum_ok` is false: with the
  default checksum policy that never runs, and under
  `ChecksumPolicy.OPTIONAL` false means the sentence had no checksum.
  Count failures in the dashboard by pulling with `next_sentence()`
  and catching `EnvelopeError`; in the other two, drop the column or
  print the three states. The smoke tests in `test_examples.py` hold
  the output. [py][ready]
- [ ] Split the Type 24 Part B vendor ID into its three parts
  `StaticDataB24B::vendor_id` reads all 42 bits as seven 6-bit
  characters. ITU-R M.1371 defines the first 18 bits as three
  characters, the manufacturer's ID, then a 4-bit unit model code and
  a 20-bit unit serial number, so the last four characters of the
  string are not text. The doc comment says so and leaves the split to
  the caller. Decide the shape, what the all-zero field reads as, and
  whether `vendor_id` stays beside the parts. Breaking, and the Python
  bindings mirror it. [ais][draft]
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
- [ ] Build the lib crates for a target without std in CI
  Four of the five lib crates declare `#![no_std]` and do not build without
  std (`thumbv7em-none-eabihf`, 2026-12-10; `marlin-field` builds). Two
  causes: `thiserror` is pulled with its default `std` feature, and
  marlin-nmea-0183 calls `f64::trunc`, which resolves only while std is
  linked. With `default-features = false` on `thiserror` the envelope, ais
  and klv crates build. Fix both, then build that target in `just ci` and
  CI. All five build for `wasm32-unknown-unknown`. [ci][ready]
- [ ] Run the fuzz-release targets in parallel
  `just fuzz-release` runs the eleven targets one after another, eleven
  hours of wall time, though each needs one CPU-hour. The 0.3.0 run and the run of
  2026-12-10 were started side by side by hand. [ci][draft]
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
- [ ] Decode AIS Type 28, the single-slot AtoN report
  Edition 6 of ITU-R M.1371 adds Message 28 (§A7-3.26, Tables 84 and
  85): 168 bits with the position of an AtoN, a station type, a 7-bit
  AtoN type (Table 72 extended by Table 85), an IALA MRN, a dimensions
  type with two dimensions, an on-station status and an authentication
  flag. It lands in `Other` today. The tables disagree with themselves
  in places (the dimensions type a note cites, two codes for
  on-station), so read them against the PDF before naming anything.
  Nothing asks for it yet. [ais][draft]
- [ ] Run every fuzz target in the CI fuzz-smoke job
  `.github/workflows/ci.yml` runs only `just fuzz envelope 30`, one of
  eleven targets, so the other ten are fuzzed only when someone runs
  `fuzz-smoke-all` or `fuzz-release` by hand. Run `just fuzz-smoke-all`
  in the nightly job (about six minutes of fuzzing), or a matrix of the
  eleven. While there: the targets are listed by hand in
  `fuzz/Cargo.toml`, three places of the `justfile` and
  `fuzz/README.md`, which lacked three of them until 2026-12-14. A loop
  over `cargo fuzz list` in the recipes would make `fuzz/Cargo.toml` the
  one list; decide that with it. [ci][ready]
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
