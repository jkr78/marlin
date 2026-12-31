# Marlin — TODO

Open cards, new ones on top. Closed cards move to `ARCHIVE.md` in the
commit that closes them.

---

## New tasks

- [ ] Name the source of the recorded 0183 test sentences
  Four tests of marlin-nmea-0183 decode a sentence that reads as
  recorded and name no file and no licence. Three lines are in gpsd
  (BSD-2-Clause, a copy read 2027-01-01): the RMC of
  `decode_rmc_variation_of_999_9_is_invalid` in
  `test/daemon/cat-ms352.log`, and the VTG of `vtg.rs` and the GGA
  of `decode_gga_of_13_fields_has_no_station_id` in
  `test/daemon/saab-r4.log`. The GLL of `decode_gll_full_with_mode`
  is in no file of gpsd's `test` directory. Cite the three, and
  find the GLL or say that it is synthetic.
  Found 2027-01-01 at the review of the Type 1 sample. [nmea-0183][ready]
- [ ] Check that the sample GGA is an example of NMEA 0183
  `$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47`
  is called an "NMEA 0183 specification example" in the catalogue
  of the envelope fixtures and a "classic" one in `golden.rs`, in
  the crate doc of marlin-nmea-0183 and in the test name
  `decode_gga_classic_spec_example`. Nobody has checked that the
  standard holds it. Find where it comes from and cite that, or
  call it the workspace's sample GGA and drop "specification".
  Found 2027-01-01 at the review of the Type 1 sample. [nmea-0183][draft]
- [ ] Remove the Regenerating section of the envelope fixtures README
  `crates/marlin-nmea-envelope/tests/fixtures/README.md` says a
  Python snippet under `scripts/` writes the fixtures and that
  hand-editing is discouraged. No such script is in the repository,
  and the section has said so since the first commit. Delete the
  section, or say that the files are edited by hand and that the
  golden tests check each checksum.
  Found 2027-01-01 with the source of the Type 1 sample. [envelope][ready]
- [ ] Cite a public source for the short Type 21 sentence
  The 246-bit Type 21 of `04_type21_short.nmea` and of the T21-neg
  test of `aid_to_navigation_report.rs` names a line of a file in a
  private repository as its source, and that line now holds another
  sentence. The sentence is in `squidpickles/ais`
  (`src/messages/aid_to_navigation_report.rs`) and in
  `sarfata/kbox-firmware` (`tools/nmea-tester/nmea-sample.log`).
  Check the licence of each, pick one and cite it at both sites.
  Found 2027-01-01 with the source of the Type 1 sample. [ais][ready]
- [ ] Test the floor check of the Type 24 dispatcher
  `decode_static_data_b` fails a payload below 160 bits before it
  reads the part number. With that check removed, all 398 unit
  tests of marlin-ais pass (run 2027-01-01 on a copy): a Part A or
  a Part B below 160 bits still fails at the floor of its own
  decoder. A reserved part number of 40 to 159 bits would decode to
  `Reserved`, where the rustdoc says `PayloadTooShort`. Add a test
  that a reserved part number at 159 bits fails.
  Found 2027-01-01 at the review of the longer-payload tests. [ais][ready]
- [ ] Report the message type and both lengths in an AIS floor failure
  `AisError::PayloadTooShort` is a unit variant, and its text is
  "payload too short for the chosen decoder" for every message type
  and length. `NotEnoughFields` of marlin-nmea-0183 carries
  `expected` and `got`. A caller that counts failures by message
  type reads the payload again. Decide: a variant beside it with the
  message type, the floor and the bit count (ADR-0013), or a change
  to the unit variant before 0.4.0 is released. A body decoder
  knows its message type, so it can raise the failure itself.
  Found 2026-12-24 in pull request #10. [ais][draft]
- [ ] Settle whether the Python AisError gets a variant
  `EnvelopeError`, `EnvelopeGroupError`, `Nmea0183DecodeError` and
  the three KLV errors carry `variant`, the name of the Rust variant
  in snake case. `AisError` has none, and its docstring says so:
  "the message names the fault". A caller tells a bad armor
  character from a short payload by the text of the message. If it
  gets one: set it on `AisError` and its subclasses, type it as a
  `Literal` in the stub, and list the tags in the docstring and the
  guide.
  Found 2026-12-24 in pull request #10. [py][draft]
- [ ] Settle whether a decoded AIS message says how long its payload was
  A body decoder ignores the bits past its layout, and only `Other`
  keeps `total_bits`. A caller of the parser cannot tell a Type 27
  of 96 bits from one of 168, which gpsd calls the more common, or
  a Type 1 of 168 from one of 204. Of two Type 27 of 168 bits read,
  one is a whole message with its frame check sequence after it,
  and one gives a ship at 57 kn with a repeat indicator the standard
  does not allow. Options: `total_bits` on `AisMessage`, a failure
  the caller asks for, or nothing.
  Found 2026-12-24 in pull request #10. [ais][draft]
- [ ] Settle whether an AIS payload one armor character short decodes
  A Type 18 of 162 bits is a message failure: the floor is 168, and
  gpsd and libais fail it too. One such payload came with a pull
  request, without the sentence of its receiver. It holds a whole
  position, and its 13 bits of communication state begin the fixed
  state of a Class B "CS" unit. Its sender counts 4 such per
  million, not checked. A floor follows traffic (ADR-0008): 168 as
  now, or 162 with a `radio_status` that can be not available,
  which Types 1 to 3 were refused at 163. Zero bits in place of the
  lost ones would be a value nobody sent.
  Found 2026-12-24 in pull request #10. [ais][draft]
- [ ] Give a decoded AIS message its message type number
  Only `AisMessageBody::Other` carries `msg_type`. A caller that
  publishes the type number of every message writes its own match
  from variant to number (1, 2, 3, 4, 5, 9, 11, 18, 19, 21, 24, 27). Add
  an accessor on `AisMessageBody` that gives the number for every
  variant, 24 for both parts of Type 24, with a test per variant.
  Found 2026-12-24 while ais-ingest moved to `main`. [ais][ready]
- [ ] Give every coded enum of marlin-ais a code()
  `NavStatus`, `EpfdType`, `ManoeuvreIndicator`, `PositioningStatus`,
  `AtonType` and `ShipType` have `code() -> u8`. `TransmitPower`,
  `VdesCapabilities`, `AltitudeSensor` and `AisVersion` have none, so
  a caller that carries the number writes a match for each of the
  four. Add `code()` to the four, with a test that it is the number
  the decoder read.
  Found 2026-12-24 while ais-ingest moved to `main`. [ais][ready]
- [ ] Correct the docs of the reassembler timeout and the sequential id
  `AisReassembler::with_timeout_ms` (`reassembly.rs`) says "a partial
  older than `timeout_ms` is discarded"; `tick` measures the time
  since the last fragment of the partial, not since the first. The
  doc of `AivdmHeader::sequential_id` (`aivdm.rs`) says `None` for a
  single-fragment message; `parse_aivdm_wrapper` gives `Some` when
  such a sentence carries an id. Say in each what the code does.
  Found 2026-12-24 while ais-ingest moved to `main`. [ais][ready]
- [ ] Stop the macOS wheel job from failing a run for lack of a runner
  The `universal2-apple-darwin` job of `python-bindings.yml` runs on
  `macos-latest`, arm64. GitHub offers a job to a runner three times,
  5 minutes apart, and cancels it at 15: no setting moves that. Since
  2026-12-14, 15 of 82 jobs got no runner. A probe on 2026-12-23: arm64
  died 11 times in 18 (`macos-15` too), Intel 0 in 12, and
  `continue-on-error` left each run failed. Decided 2026-12-23: keep
  arm64, since an Intel runner loads the x86_64 half alone. GitHub
  plans more capacity for January and February
  (actions/runner-images#15291). Count again in March: if jobs still
  die, move to `macos-26-intel`. [ci][blocked:GitHub adds arm64 capacity]
- [ ] Read a number of 309 digits or more as invalid
  `number` of marlin-nmea-0183 (`util.rs`) parses numeric text
  through `FromStr`, and Rust reads 309 digits or more as infinity.
  An `f64` field then holds `Value(inf)`: the speeds, the altitude
  and the HDOP did for 400 digits (run 2026-12-23 in a review). The
  doc of `numeric_text` says `inf` never becomes a value. The
  one-shot source has no line bound, and the streaming one allows
  4096 bytes. The nine angle fields and the three `E`/`W` pairs are
  invalid already, by their range. Add a decode test first, then
  make a number that is not finite `Invalid(Unparsable)`.
  Found 2026-12-23 in a grilling round. [nmea-0183][ready]
- [ ] Settle whether a negative speed or distance is a value
  The decoders of marlin-nmea-0183 read a speed, a distance and an
  HDOP as any number: `-5.0` is a value in the speed of RMC and VTG,
  in the distance, speed and CPA of TTM and in the HDOP of GGA (run
  2026-12-21). IEC 61162-1:2007 says of VTG that the speed over the
  ground "should always be non-negative", and states no range for
  the others. Decide for each field which number is
  `Invalid(Unparsable)`, as was done for an angle (ADR-0032), then
  hold each bound with a test.
  Found 2026-12-21 in a survey. [nmea-0183][draft]
- [ ] Read the fraction of a UTC time from bytes
  The `from_str` of `UtcTime` (`utc_time.rs`) reads the fraction by
  collecting three chars into a `String` and parsing it, behind a
  check for ASCII digits some lines above. The parse has an error
  branch no text can reach, and no test holds the check: without it
  `123519.+12` would read as 12 ms, since `u16::from_str` takes a
  plus sign (read, not run). Add the test first, then read the
  digits as bytes with no allocation, as the pairs are read.
  Found 2026-12-19 in a review. [nmea-0183][ready]
- [ ] Hold the range and length bounds of a UTC time and date with tests
  Mutants of the `from_str` of `UtcTime` and of `UtcDate`
  (`utc_time.rs`) pass every test: a minute of 60, a second of 61, a
  day of 32, a month of 0 and a date longer than six bytes are each
  accepted by one. Tests hold the hour, a month above 12, a day of
  0 and a text that is too short. Add a test for each bound that
  has none. Found 2026-12-19 in a review. [nmea-0183][ready]
- [ ] Drop the allow of dead_code on the test fixture modules
  The `testing.rs` of marlin-ais, marlin-klv, marlin-nmea-0183 and
  marlin-nmea-envelope each open with an allow of `dead_code`. None
  suppresses anything under `--all-targets`, with the default
  features or with all of them, on stable and on 1.82. Without it an
  unused fixture fails the build. Check first that a narrower build
  (one crate, one feature, `--lib` alone) leaves no fixture unused.
  Measured 2026-12-19, rustc 1.100.1. [crates][ready]
- [ ] Settle whether an OverflowError test names its message
  A test of the bindings that gives invalid input names the exact
  error, with `match=`. The tests of an integer that no machine word
  holds differ: `test_ais.py` and `test_nmea.py` assert
  `OverflowError` alone, and `test_nmea.py` says why (the message
  comes from the conversion of the argument and has changed wording),
  while `test_klv.py` passes `match=`. Decide which, state the
  exception in the rule if there is one, and align the three files.
  Found 2026-12-19 in a review. [py][draft]
- [ ] Assert in the BitReader fuzz target that a string stops at the end
  The header of `fuzz/fuzz_targets/ais_bit_reader.rs` says a string
  must stop at the end, and the `string` arm discards its result, so
  the target holds where a `string` leaves the cursor and nothing of
  what it returns. The target knows the end, and `position()` gives it
  the cursor: assert that
  `string(n)` has `n` characters, or as many as start before the end
  when those are fewer. The unit tests of `string` hold the rule; the
  target would hold it across the mixes of reads that no test writes.
  Found 2026-12-19 in a review. [ais][ready]
- [ ] Make the binding classes pickle
  No binding class pickles: `pickle.dumps` of a decoded message raises
  `TypeError: cannot pickle 'marlin.ais.AisMessage' object`. So a worker
  process of `multiprocessing` or of `concurrent.futures` cannot hand a
  decoded message to its parent, and a `PartialDiscardedError` or a
  `GroupDiscardedError` that the bindings raise does not pickle either,
  for the record it carries. Decide how a class says what it is built
  from (the constructors take their fields by keyword), which classes
  are in (messages and records; parsers hold state), and whether a
  pickle is read by a later version. Found 2026-12-19 while naming the
  modules of the exceptions. [py][draft]
- [ ] Have Dependabot propose the cargo updates of the bindings
  `.github/dependabot.yml` names the actions alone, so nothing proposes
  a newer pyo3 for `bindings/python/Cargo.lock` between two releases;
  the release steps refresh the file. The one run of Dependabot on that
  directory, the security update of pyo3 of 2026-12-18, failed with
  `dependency_file_not_supported`, before the lockfile was tracked.
  Find the cause first: the path dependencies on `../../crates` are one
  suspect. Then decide on a `cargo` entry for `/bindings/python`, and
  whether `/` gets one too. Found 2026-12-19 while tracking the
  lockfile. [ci][draft]
- [ ] Import the aarch64 wheel of the bindings in CI
  The wheel job of `python-bindings.yml` builds the aarch64 Linux wheel
  on an x86_64 runner, which cannot load it, so the step that installs
  and imports each wheel skips it: that wheel reaches PyPI unloaded.
  Build it on an arm64 runner, where the step can run; check first
  which arm64 runner labels the repository can use. The x86_64 half of
  the macOS universal2 wheel is unloaded too, on an arm64 runner:
  decide whether an Intel runner is worth it. Found 2026-12-19 in the
  move to pyo3 0.30. [ci][draft]
- [ ] Let pyo3 name the variant classes of the bindings
  `name_and_document_variants` (`bindings/python/src/field.rs`) sets
  `__name__`, `__qualname__` and `__doc__` on each variant class of a
  sum type. pyo3 0.30 gives both names itself (tried 2026-12-19 with
  the three `setattr` off: `Value` and `FieldState.Value`) and takes
  the docstring from the doc comment on the Rust variant, which today
  only points at `VARIANTS`. Take out the two name lines once a test
  holds both names for each sum type. Decide whether the docstrings
  move to the Rust variants, which ends the helper and the `VARIANTS`
  tables. [py][draft]
- [ ] Run the bindings on a free-threaded Python before claiming it
  The extension module says `gil_used = true`, so a free-threaded
  interpreter turns the GIL on when it imports `marlin`; pyo3 0.28 and
  later would otherwise declare the module safe without it. Such an
  interpreter cannot load the `cp310-abi3` wheels, so this reaches a
  build from the sdist alone. To support it: a CI job on 3.15t that
  builds from source and runs the tests, a decision on what two
  threads that share one parser get (pyo3 raises on the second
  borrow), and a wheel that such an interpreter loads: pyo3 0.30 has
  the features `abi3t` and `abi3t-py315` for one. Found 2026-12-19 in
  the move to pyo3 0.30. [py][draft]
- [ ] Drop the extension-module feature of pyo3 from the bindings
  `bindings/python/Cargo.toml` and `[tool.maturin]` of `pyproject.toml`
  turn on `pyo3/extension-module`. The guide of pyo3 0.30 calls the
  feature deprecated: remove it and build with maturin 1.9.4 or later,
  which sets `PYO3_BUILD_EXTENSION_MODULE` in its place. 0.30.1 still
  takes the feature without a warning. The range of maturin is
  `>=1.7,<2.0` in three places (twice in `pyproject.toml`, once in
  `python-bindings.yml`) and moves with it. `py-lint` and `py-msrv`
  call cargo with no maturin, so they must set the variable too, or
  they need an interpreter again. Not tried; the wheel job imports
  what it builds. Found 2026-12-19, move to pyo3 0.30. [py][draft]
- [ ] Hold what the bindings workflow fetches at run time to a version
  The lockfile holds the actions, not what they and the steps
  download when they run. In `python-bindings.yml`,
  `PyO3/maturin-action` takes the newest maturin that
  `pyproject.toml` allows, with no checksum in v1.51.0, and
  `:latest` manylinux images; the sdist job runs
  `pip install 'maturin>=1.7,<2.0'`. In `ci.yml`,
  `cargo install cargo-fuzz` takes the newest. The first three
  decide what goes into the wheels and the sdist. Inputs exist
  (`maturin-version`, `container`); Dependabot follows none of
  them. Found 2026-12-18 while locking the actions. [ci][draft]
- [ ] Bind the trusted publisher of marlin-py to the environment pypi
  The `publish` job of `python-bindings.yml` runs in the environment
  `pypi`, which holds it for an approval and takes `v*` tags alone. The
  trusted publisher at pypi.org names no environment yet, so it takes a
  token from any job of that workflow. It takes the owner of the
  project: at pypi.org, marlin-py, Publishing, add a GitHub publisher
  (owner `jkr78`, repository `marlin`, workflow `python-bindings.yml`,
  environment `pypi`), then remove the old one before the next tag, or
  the old one hides a mistake in the new. Then rewrite the paragraph on
  the pending publisher above the job, which describes the first
  publish. The next tag is the proof. [ci][ready]
- [ ] Pin the Documentation URL of marlin-py to the release tag
  `[project.urls]` of `bindings/python/pyproject.toml` sends the
  Documentation link of the PyPI page to `tree/main/bindings/python`,
  so the page of a release shows the docs of whatever `main` holds;
  for 0.3.0 that is hundreds of commits later. Point it at
  `tree/vX.Y.Z/bindings/python`, bump it in the prepare commit, and
  have `scripts/check_release.py` hold it to the version. Changelog
  stays on `main`, and the docs.rs links on `latest`. Found
  2026-12-18 while pinning the links of the README. [py][ready]
- [ ] Make the stub module docstrings agree with the runtime ones
  The module docstring of each of the six stubs differs from the
  runtime one, and no test compares them. They are not copies that
  drifted: the stubs of `marlin.ais` and `marlin.field` say how a
  constructor coerces a value, in about 100 words the runtime lacks;
  the runtime `marlin` has 97 words and its stub 18; each stub opens
  "Type stubs for". Decide first what a module docstring is for and
  which side is written, then whether `test_stub_agreement.py` holds
  them. The `marlin.ais` stub cites ADR-0009, which a reader of the
  wheel cannot open, and the runtime `marlin.envelope` says "any
  shape", a word the glossary avoids. Measured 2026-12-18. [py][draft]
- [ ] Give every stub member the docstring it has at runtime
  A property, method or function can have a docstring at runtime and
  none in its stub, so `help()` describes it and a hover shows the
  type alone. `test_stub_agreement.py` compares the words only where
  the stub has a docstring, so nothing holds the gap. Counted
  2026-12-31: 8 of 21 module functions (`parse` and `parse_line` of
  `marlin.envelope`, six of `marlin.klv`) and about 18 methods,
  beside the 31 properties measured 2026-12-17. First make the test
  fail for a stub member that is short, then copy each docstring
  from its doc comment. [py][ready]
- [ ] Check the cause of a discarded group before raising its error
  `DiscardedGroup` reads its cause when `.cause` or `repr` is asked.
  So for a `GroupDiscardCause` the bindings do not know, `ais_err`
  raises a `GroupDiscardedError`, which lenient iteration skips, and
  the `RuntimeError` of an unsupported variant shows only later. An
  unsupported variant must never pass for a `MarlinError`. Check the
  cause in `ais_err` first, as it does for `PartialDiscardedError`.
  All four causes are bound today, so no test reaches it. [py][ready]
- [ ] Give each stub class the docstring it has at runtime
  32 classes have a docstring at runtime and none in their stub, so
  `help()` describes them and an editor shows nothing: 26 of
  `marlin.nmea` (enums, `UtcTime`, `UtcDate`, the sentence classes,
  `DecodeOptions`), 5 of `marlin.ais` (`AisVersion`, `StaticDataB24A`,
  `Other`, `AisMessage`, `BitReader`) and `RawSentence` of
  `marlin.envelope`. Write each stub docstring from the Rust doc
  comment, word for word: a test holds the two together. [py][ready]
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
- [ ] Fail the tests when a stub lacks a docstring the runtime has
  `test_a_stub_docstring_says_what_the_runtime_one_says` compares the
  docstrings a stub has, so one that is deleted, or was never written,
  passes. 81 are missing: 63 by the two cards for the stub docstrings
  of properties and of classes, and 18 that this card owns, 8
  functions such as `marlin.klv.tags` and 10 methods such as
  `BitReader.u`. When those two land, copy the 18 and walk the runtime
  side: every docstring the runtime has on a public class, function,
  method or property stands in the stub with the same words. Measured
  2026-12-18. [py][blocked:the two cards for the missing stub docstrings]
- [ ] Replace lint allows with expect and a reason
  `#[expect(..., reason = "...")]` fails clippy once the suppression is
  no longer needed and keeps the reason in the attribute; the MSRV,
  1.82, takes it. The cast lints on non-test code are expects since
  2026-12-19. About 49 allows stand there still: 16 of
  `indexing_slicing`, 9 of `too_many_arguments`, 8 of
  `struct_excessive_bools` and smaller groups, 25 of them in the
  bindings. Each suppresses something as of that day. Move each. One
  that fires only under some `cfg` or feature stays an allow, as do
  the blocks of the test modules, so `clippy::allow_attributes`, which
  flags every outer allow, cannot hold the rule. [crates][ready]
- [ ] Remember how far Streaming scanned an unfinished attempt
  `Streaming` scans an unfinished attempt from its first byte on every
  pull, so the work is quadratic in the attempt's length when the bytes
  arrive in small feeds. The maximum line length bounds it: an attempt
  that never ends, fed a byte at a time with a pull after each, costs
  3.5 ms at the default 4096 bytes and 0.86 s at 64 KiB (2026-12-15). So
  the caller that pays has raised the maximum far and reads a few bytes
  at a time, and a sender that trickles bytes can make it pay. A line
  end closes the attempt. Fix: keep the scan position with the attempt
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
  attribution required), and live captures of 2026-12-09 exist. Pull request
  #10 has two payloads of a production feed, a Type 18 of 162 bits and a
  Type 27 of 168, without the sentences as their receiver wrote them.
  [ais][ready]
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
- [ ] Decode AIS binary Types 6 and 8
  Still routed to `Other`. The 2026-09-22 Kystverket capture has 78 of
  them, and they have no consumer use yet. Before adding the binding
  classes, read the archived card "Generate each binding class from one
  field list". Types 4, 11 and 27, once part of this card, have cards
  of their own.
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
  `AtonType` is `#[non_exhaustive]` from 0.4.0, so codes 32 to 50 of
  Table 85 can be named there. Nothing asks for it yet. [ais][draft]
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
