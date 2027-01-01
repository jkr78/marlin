# Marlin — closed TODO cards

Cards closed in `TODO.md` move here in the commit that closes them,
newest on top.

- [x] Report the message type and both lengths in an AIS floor failure **DONE 2027-01-01**
  `AisError::PayloadTooShort` is a unit variant, and its text is
  "payload too short for the chosen decoder" for every message type
  and length. `NotEnoughFields` of marlin-nmea-0183 carries
  `expected` and `got`. A caller that counts failures by message
  type reads the payload again. Decide: a variant beside it with the
  message type, the floor and the bit count (ADR-0013), or a change
  to the unit variant before 0.4.0 is released. A body decoder
  knows its message type, so it can raise the failure itself.
  Found 2026-12-24 in pull request #10. [ais][draft]
  Landed: a variant beside it, `AisError::PayloadBelowFloor` with
  `msg_type`, `floor_bits` and `total_bits`, which every body
  decoder returns for a payload below its floor. The message type
  is the payload's own, so a decoder that takes several names the
  one sent. `PayloadTooShort` stays a unit variant for a payload
  too short to hold the message type and the repeat indicator,
  and its text says so. A Type 24 part decoder given under 40 bits
  returns the new variant with its own floor. `AisError` is 24
  bytes, where the size test held it at 16. In Python the payload
  raises `PayloadBelowFloorError`, a subclass of `AisError` with
  the three numbers as attributes.
- [x] Test the floor check of the Type 24 dispatcher **DONE 2027-01-01**
  `decode_static_data_b` fails a payload below 160 bits before it
  reads the part number. With that check removed, all 398 unit
  tests of marlin-ais pass (run 2027-01-01 on a copy): a Part A or
  a Part B below 160 bits still fails at the floor of its own
  decoder. A reserved part number of 40 to 159 bits would decode to
  `Reserved`, where the rustdoc says `PayloadTooShort`. Add a test
  that a reserved part number at 159 bits fails.
  Found 2027-01-01 at the review of the longer-payload tests. [ais][ready]
  Landed: `dispatcher_fails_a_reserved_part_number_below_its_floor`
  reads a payload of each reserved part number, 2 and 3, at 159
  bits, where it fails, and at 160 bits, where it decodes to
  `Reserved`. The floor of a Type 24 stays 160 bits whatever its
  part: the standard defines no shorter one. The rule is held once,
  beside the check; `decode_message` passes the failure on.
- [x] Write the recorded AIS test sentences with their own checksum **DONE 2027-01-01**
  A recorded sentence is written whole, so that its checksum holds
  it unchanged: the tests of marlin-nmea-0183 do so since
  2027-01-01. A dozen or so tests of marlin-ais cite gpsd or a
  pull request and hand the payload alone to `armor::decode`;
  others cite gpsd and let `build_aivdm` compute the checksums. A
  character changed in bits that no assertion reads passes there.
  Decide: each moves to a whole sentence, or "the payload of" a
  recorded sentence stays an allowed citation in a test of a body
  decoder, which takes bits.
  Found 2027-01-01 with the source of the short Type 21. [ais][draft]
  Landed: both, by what the source has. A sentence that its source
  has whole, and that the test feeds as sent, is written whole.
  Eleven tests of body decoders read their bits out of the sentence
  through `sentence_bits`, the two Type 21 tests of gpsd feed its
  four sentences, and the Type 27 test of the repeat indicator
  writes three of its four whole. Ten of those tests cite gpsd.
  The eleventh cites pull request #2, which held its sentence
  whole as a seed of its fuzz corpus. "The payload of" stays where
  the source gives a payload and no sentence (pull request #10) and
  where a test builds its own sentences around the payload (the
  Type 5 pair of gpsd `www/AIVDM.adoc`); nothing holds those to
  their source. Three Type 4 sentences are of the error and corner
  case tests of gpsd, which names no provider for them: their
  comments say "its origin not stated" and do not call them
  recorded.
- [x] Rename the tests that say a message is rejected **CANCELLED 2027-01-01** a rename with no behaviour behind it; reopen at the next change that touches one of those tests, for the tests of its file
  GLOSSARY.md lists "rejection" as a word to avoid under Message
  failure: a message fails. Eleven test names of marlin-ais say
  `rejected` (eight files, `too_short_payload_is_rejected` among
  them), and eight test names of the other crates do. A new test
  takes the glossary's word, as
  `a_recorded_type_21_of_268_bits_is_below_the_floor` does.
  Found 2027-01-01 at the review of the short Type 21. [ais]
  Renamed 2027-01-01: the eleven of marlin-ais, in the change that
  gave a payload below its floor a variant of its own and touched
  each of them. The eight of the other crates stay as they are, on
  the same trigger.
- [x] Decide whether a Type 21 of 268 bits decodes **CANCELLED 2027-01-01** one reporter's records show them, two captures show none and gpsd does not decode them either; reopen when a consumer's feed shows a Type 21 below 272 bits
  `decode_aid_to_navigation_report` fails a payload below 272 bits.
  The reporter of pyais issue 46 tested 6 million records, and
  pyais failed on about 40% of their Type 21 reports for missing
  bits; the count does not separate a short sentence from a lone
  fragment. The sentence of `04_type21_short.nmea` is one of the
  short ones: 268 bits, without the RAIM, virtual-AtoN and
  assigned-mode flags and the spare bit. pyais reads it and gives
  no value for the three flags. All 372 single-sentence Type 21 of
  pyais `tests/nmea-sample` and all 174 of the Kystverket capture
  of 2026-10-02 have 272 bits or more. Type 5 has a floor of 420
  bits for a layout of 424, for transmitters that send fewer. A
  guess, not checked: 272 is 45 times 6 plus 2, so an encoder that
  writes `bits / 6` characters and `bits % 6` as the fill bits
  makes this sentence of a whole Type 21, and the fault would be
  in a relay, not in the station.
  Found 2027-01-01 with the source of the short Type 21. [ais]
- [x] Cite a public source for the short Type 21 sentence **DONE 2027-01-01**
  The 246-bit Type 21 of `04_type21_short.nmea` and of the T21-neg
  test of `aid_to_navigation_report.rs` names a line of a file in a
  private repository as its source, and that line now holds another
  sentence. The sentence is in `squidpickles/ais`
  (`src/messages/aid_to_navigation_report.rs`) and in
  `sarfata/kbox-firmware` (`tools/nmea-tester/nmea-sample.log`).
  Check the licence of each, pick one and cite it at both sites.
  Found 2027-01-01 with the source of the Type 1 sample. [ais][ready]
  Landed: the sentence had no public source. Those two repositories
  hold other sentences of the same MMSI (993692005); a search on a
  fragment that the payloads share had matched them. It is replaced
  at both sites by a recorded Type 21 of 268 bits: pyais
  `tests/test_decode.py` (MIT) has it in `test_issue_46_b`, and its
  issue 46 quotes it from a reporter's records. The golden file
  stays `[]`. The Rust test is one of its own and reads the whole
  sentence, so the checksum holds it.
- [x] Fail the AIS golden test when one of its directories is empty **CANCELLED 2027-01-01** `ais/` is tracked and inside the package, so its loss shows in a diff; reopen when AIS fixtures are read from a second place outside the bindings, or when `ais/` is found missing in a packaged tree
  `tests/golden/test_ais_fixtures.py` of the Python bindings takes
  its cases from two directories: the envelope fixtures of the
  crate and `bindings/python/tests/fixtures/ais/`. An empty
  parameter set is an error at collection, but with `ais/` gone the
  seven envelope cases keep the set non-empty: the run passes with
  nine cases fewer (1553 passed). The fix would be a check that
  each directory gives at least one case.
  Found 2027-01-01 at the review of the envelope fixtures. [py]
- [x] Hold the Python copy of the envelope fixtures to the crate's **DONE 2027-01-01**
  `bindings/python/tests/fixtures/envelope/` is a copy of the seven
  `.nmea` files of `crates/marlin-nmea-envelope/tests/fixtures/`,
  made by hand with `cp`. No test or recipe compares the two, so a
  fixture changed in the crate leaves the Python golden tests
  reading the old bytes. Decide: have the Python tests read the
  crate's files (the copy may be there so that the tests of the
  bindings run without the workspace), or add a check that the two
  are equal. They are byte-identical as of 2027-01-01.
  Found 2027-01-01 with the Regenerating section. [py][draft]
  Landed: the copy is deleted. The three golden tests and the tests
  of the examples read the crate's directory in place, so there is
  one set of bytes. The copy was not needed to run the tests without
  the workspace: the bindings build from the crates by path, and the
  source distribution carries the crate's fixtures at the same path
  as a checkout does. A fixture added in the crate, or changed so
  that a layer decodes something else, now fails `just py-ci` until
  the golden files are written again. An empty parameter set is an
  error at collection, so the run fails where it was a skip when the
  crate's fixture directory is lost.
- [x] Remove the Regenerating section of the envelope fixtures README **DONE 2027-01-01**
  `crates/marlin-nmea-envelope/tests/fixtures/README.md` says a
  Python snippet under `scripts/` writes the fixtures and that
  hand-editing is discouraged. No such script is in the repository,
  and the section has said so since the first commit. Delete the
  section, or say that the files are edited by hand and that the
  golden tests check each checksum.
  Found 2027-01-01 with the source of the Type 1 sample. [envelope][ready]
  Landed: the section is deleted, with nothing in its place. No
  snippet that writes the fixtures was ever committed: the first
  commit adds no file under `scripts/` and holds no such snippet
  elsewhere, and none of the five scripts there now writes a
  fixture. A fixture can only be edited by hand, and the README
  does not say so.
- [x] Check that the sample GGA is an example of NMEA 0183 **DONE 2027-01-01**
  `$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47`
  is called an "NMEA 0183 specification example" in the catalogue
  of the envelope fixtures and a "classic" one in `golden.rs`, in
  the crate doc of marlin-nmea-0183 and in the test name
  `decode_gga_classic_spec_example`. Nobody has checked that the
  standard holds it. Find where it comes from and cite that, or
  call it the workspace's sample GGA and drop "specification".
  Found 2027-01-01 at the review of the Type 1 sample. [nmea-0183][draft]
  Landed: the one edition read does not hold it. IEC 61162-1:2007,
  which is aligned with NMEA 0183 version 3.01, gives GGA as a
  template of field names and prints no such sentence (its 140
  pages searched 2027-01-01). No edition of NMEA 0183 itself was
  read: not version 2, 4.00, 4.10 or 4.11. The sentence is the
  example of a GGA on Dale DePriest's page "NMEA data" of
  gpsinformation.org, which holds it with `*47` in the capture of
  the Wayback Machine of 2002-10-28, the earliest capture of that
  address. The page reserves all rights, and its capture of
  2020-10-20 says that none of its information comes from the
  standard. The sentence stays at every site. Row 01 of the
  catalogue of the envelope fixtures calls it the workspace's
  sample GGA and cites the page; row 04 says that its RMC is the RMC
  example of the same page with the checksum in lower case. "Classic"
  is gone from `golden.rs`, from the crate doc of marlin-nmea-0183
  and from a comment of `position_report_a.rs` that called the
  position of the sentence a classic one, and the test is
  `decode_gga_reads_the_sample`.
- [x] Name the source of the recorded 0183 test sentences **DONE 2027-01-01**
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
  Landed: nine tests named no file, not four: eight named a sender
  or a document and one nothing. The GLL is in gpsd: it is the
  example in the comment of `processGLL` in
  `drivers/driver_nmea0183.c`, which the first search missed
  because it read the `test` directory alone. Each of the nine now
  names its file and its licence and says whether the sentence is a
  line of a capture or an example that an author wrote. Six are
  lines of gpsd captures in `test/daemon` (BSD-2-Clause, commit
  8a6f165): the three of the card, a GGA of `rst39.log`, a GGA of
  `hemi.log` and a VTG of `ublox-lea-5q.log`. One is a VTG of the
  NOAA Ship Okeanos Explorer, cruise EX1705, in
  `DGPS-VTG_20170428-000000.Raw` of NCEI Accession 0163984 (version
  3.3, read 2027-01-01), where the logger's date and time stand
  before it on the line. The NCEI record of the cruise,
  `gov.noaa.ncei.oer:EX1705_COLLECTION`, gives CC0-1.0 and names
  the accession; the record of the accession gives no licence. Two
  are examples of gpsd: the GLL, and the 12-field GGA of
  `www/NMEA.adoc`, which is a line of `test/daemon/ublox-8.log`
  with its last two commas cut. Six of the tests gave a body to a
  helper that computed the checksum; they now give the sentence
  with the checksum of its source, so a changed character fails the
  test. No sentence changed.
- [x] Find where the Type 1 sample of the workspace came from **DONE 2027-01-01**
  The sentence `!AIVDM,1,1,,A,13aGmP0P00PD;88MD5MTDww@2<0L,0*23` is
  the Type 1 of the rustdoc examples, the parser tests, an envelope
  fixture and the Python vectors, and no file names its source. It
  is in no file of gpsd (commit 8a6f165, read 2027-01-01). A GitHub
  code search found it in no other repository, which its punctuation
  may explain. Find the source and cite it with its licence, or say
  where the sentence is defined that it is the workspace's own.
  Found 2027-01-01 with the source of the Type 5 fixture. [ais][draft]
  Landed: the sentence has no source. It is in no other public code
  and on no web page that a search found, apart from marlin's own
  package page. A search for one token of its payload finds
  `!AIVDM,1,1,,A,133m@ogP00PD;88MD5MTDww@2D7k,0*46` in ten
  repositories, marnav's tests among them. The two payloads have
  the same bits from the rate of turn to the RAIM flag:
  51.229637° N, 4.407047° E, a course over ground of 110.7° and a
  timestamp of 40. The MMSI, the navigational status and the radio
  status differ. Where the other sentence came from was not found.
  Nothing shows how the sample was made; it is in the first commit.
  The row of `03_aivdm_encapsulation.nmea` in the catalogue of the
  envelope fixtures now says that the sample is synthetic and names
  the other sentence. Five Rust test names, one of them with
  "annex5", one Python test name and two comments called the
  sentence "classic"; they now say "sample". The sentence is
  unchanged.
- [x] Find where the Type 5 fixture of the parser tests came from **DONE 2027-01-01**
  `parser.rs` says `TYPE5_FRAG_A` and `TYPE5_FRAG_B` are "taken from
  the gpsd AIS test corpus (public domain)". Neither fragment is in
  gpsd's `test/sample.aivdm` (read 2027-01-01, the only gpsd file
  checked), the payload is 454 bits where a Type 5 is 424, and the
  other fixtures of the crate cite gpsd as BSD-2-Clause. Find the
  source and cite it with its licence, or replace the fixture with
  a recorded Type 5 that is cited.
  Found 2027-01-01 at the review of the longer-payload tests. [ais][draft]
  Landed: `TYPE5_FRAG_A` is the first payload of the multi-fragment
  example of gpsd `www/AIVDM.adoc` (BSD-2-Clause), whose second
  payload is `1@0000000000000`. `TYPE5_FRAG_B` was in no file of
  gpsd and in no other public code that a search found, and gave a
  destination of `SEATTLENF]ISA` where the pair of the document
  gives `SEATTLE`. The second payload of the document replaces it
  in the parser tests, the fuzz target and the Python vectors, each
  cited, and the payload is 424 bits. The two Python tests that held
  values of the old pair now hold `SEATTLE` and a DTE bit of 0.
- [x] Test that every AIS body decoder ignores bits past its layout **DONE 2027-01-01**
  A layout takes more bits than it needs and ignores them, and no
  test holds that for five floor checks. With those of Types 1 to
  3, 18, 19 and both parts of Type 24 changed to fail every length
  but their own, all 349 unit tests of marlin-ais pass (run
  2026-12-24 on a copy). The same change fails tests of Types 5, 9
  and 21. gpsd has seen a Type 1 of 204 bits. Add a test for each of
  the five that a longer payload decodes to the body of its first
  bits.
  Found 2026-12-24 in the tests of pull request #10. [ais][ready]
  Landed: a test per decoder, named for what it holds, builds a
  payload at the layout's length, appends a tail of ones and
  compares the two bodies. The decoder of Types 1 to 3 runs, on a
  Type 1, at 8 and at 36 bits past, the 36 being a payload of 204.
  Each part of Type 24 goes through its own decoder and through
  `decode_static_data_b`, which no test held to take more than 168
  bits; Part A runs at 168, the longest that gpsd takes. Type 5
  gets a test of its own, where only fixtures of the parser tests
  held it, and the test of Type 9 compares the whole body where it
  compared the MMSI.
- [x] Head the groups of GLOSSARY.md that follow the field states **CANCELLED 2027-01-01**
  The "Field state" section also holds the terms of a message
  failure, the KLV terms and seven entries on times and statuses. A
  review of 2026-12-31 asked for headings. Three were tried (Message
  failures, KLV, Fields) and dropped at review: "Fields" misnames its
  group, since two of the seven are not single fields while nineteen
  field entries stay under other headings, and the 0.3 migration
  guide says its terms are the "Field state" entries, of which it
  uses Layout and Timestamp. Nothing reads the headings and a term
  is found by its name, so the section stays as it is. Reopen with a
  regrouping of the whole glossary, or when a reader cannot find a
  term under its heading. [docs]
- [x] Decode AIS Type 27, the AIS satellite message **DONE 2026-12-31**
  It arrives as `Other`. 96 bits (ITU-R M.1371-6 Table 83): a
  position in 1/10 min, a speed in whole knots where 62 is "62 knots
  or faster", a course in whole degrees, one bit of position
  latency, and a repeat indicator that is always 3. Receivers also
  hand it over at 168 bits, which gpsd calls the more common: in one
  such payload the 16 bits after the body are its frame check
  sequence. So the floor is 96, and a test holds a payload of 168.
  Decided 2026-12-31: `SatelliteMessage` under `Type27`, and
  `position_latency` for the bit gpsd and libais call GNSS.
  Fixtures: two samples of gpsd and two payloads of pull requests #2
  and #10. [ais][ready]
  Landed: `decode_satellite_message` reads the message type into a
  `SatelliteMessage`, under `AisMessageBody::Type27`, and in Python
  under the type tag `"type27"`. The speed and the course are whole
  numbers, a `FieldState<u8>` and a `FieldState<u16>`, and speed 62
  is `AtLeast(62)`. The latency bit is a two-variant
  `PositionLatency`. The floor is 96 and the tail of a longer payload
  is not read, so a Type 27 of 96 bits and one of 168 decode alike;
  one shorter than 96 bits, which was an `Other` of that length, is
  now a message failure. The repeat indicator is not checked: three
  of the four vectors carry 0 or 1. The two samples of gpsd decode to
  its checked values and are the Python golden fixtures and the fuzz
  seeds; the two payloads of the pull requests are Rust tests with a
  computed checksum. Not done: a decoded message does not say how
  long its payload was, which has its own card.
- [x] Give the UTC time field of a 0183 sentence one name **DONE 2026-12-31**
  GGA, GLL and RMC named the field `utc`; TTM and TLL named the same
  kind of field `utc_time`. All five are a `FieldState<UtcTime>`, and
  the Python properties and dataclass mirrors carried the same split.
  Decided 2026-12-31: `utc_time` wins, so GGA, GLL and RMC are
  renamed, and the `date` of RMC, a `FieldState<UtcDate>`, becomes
  `utc_date` beside it. Landed in Rust and Python with no alias, a
  section in the migration guide, and the glossary terms UTC time and
  UTC date. Found 2026-12-31 while naming the date and time of AIS
  Types 4 and 11. [nmea-0183]
- [x] Decode AIS Types 4 and 11, the base station report **DONE 2026-12-31**
  Both arrive as `Other`. They share one layout of 168 bits (ITU-R
  M.1371-6 Table 49). Decided 2026-12-31: one `BaseStationReport`
  under `Type4` and `Type11`; the date and time as one value type,
  `UtcDateTime`, of six field states, as `Eta` is; the transmission
  control bit, which gpsd skips as spare, read into a two-variant
  `TransmissionControl`; a floor of 168. Vectors: the five samples
  of gpsd. In a commit of its own before the decoder, the `BitReader`
  example of the guide and the tests that use Type 4 as a type that
  is not decoded move to Type 22. Binding classes are written by
  hand. [ais][ready]
  Landed: `decode_base_station_report` reads both message types into
  one `BaseStationReport`, under `AisMessageBody::Type4` and
  `Type11`, and in Python under the type tags `"type4"` and
  `"type11"`. The five samples of gpsd decode to its checked values.
  All five have the transmission control bit at 0, so `Request` is
  held by a built payload alone. The month, day, hour and minute
  partitions of the ETA moved to the shared types, where the date and
  time reads them too. A Type 4 or 11 shorter than 168 bits, which
  was an `Other` of that length, is now a message failure. The guide
  reads a Type 22 where it read a Type 4. Not done: the generation of
  binding classes from one field list, whose card stays closed.
- [x] Settle whether a GGA of 13 fields decodes **DONE 2026-12-24**
  `decode_gga` of marlin-nmea-0183 requires 14 fields. Every GGA of
  gpsd's capture of a Saab R4 AIS transponder has 13, with a valid
  checksum: `$GPGGA,130711,5012.790800,N,00806.879600,W,2,,,,,,,*6A`
  (12 of 12, counted 2026-12-23). The last field, the ID of the
  differential reference station, is absent, and each sentence is
  `NotEnoughFields`, so its position is lost with the rest. Decide
  whether a trailing field of a GGA may be absent, as the mode of a
  VTG may, then hold the choice with a test.
  Found 2026-12-23 in a count of captures. [nmea-0183][draft]
  Landed: a GGA of 13 fields decodes, and the ID of the differential
  reference station is then not available. The floor of `decode_gga`
  is 13, and a GGA of 12 fields or fewer stays `NotEnoughFields`. A
  rule now sets every 0183 floor (ADR-0034): the shortest field
  count that an edition of the standard defines, or that a sender is
  seen to write in a sentence whose checksum verifies. A floor never
  parts a number from its defined field. The fields are read by
  position: `…,M,46.9,M,0138` in 13 fields is an age of 138 s and no
  station, and the decoder does not guess which field was left out.
  The sender miscounts and writes no older edition: its RMC in the
  same capture is one field short in the middle, and decodes with an
  invalid variation and no mode. The position was not lost: the GLL
  and the RMC of the same second carry it. Not done: a floor of 12.
  gpsd's document on NMEA gives a GGA of 12 fields as its example,
  and gpsd takes one, by its source. Two field delimiters cancel in a
  checksum, so that sentence verifies with its two empty fields and
  without them. Of 10,906 GGA that verify in the logs and samples of
  four public projects, counted 2026-12-24, none has 12 fields. A
  capture that has one lowers the floor. The floors of TLL and TTM
  are older than the rule, cite no evidence and stay. Tests hold the
  sentence of the capture, the reading by position and the failure at
  12 fields; a floor of 12 or of 14 fails a test. The glossary's
  **Floor** covers a field count, and **Not available** a sentence
  that ends before the field. The changelogs of the crate and of the
  bindings have the change under Added.
- [x] Settle whether the unit letters of HDT and VTG are read **DONE 2026-12-23**
  `decode_hdt` of marlin-nmea-0183 requires the second field of an
  HDT and never reads it: `HEHDT,123.4,M` gives the same true
  heading as `HEHDT,123.4,T` (run 2026-12-23 in a review). The doc
  of `VTG_MIN_FIELDS` (`vtg.rs`) says "We don't validate the unit
  letters", on purpose, and no test holds either. The standard fixes
  each letter: `T` for HDT, and `T`, `M`, `N` and `K` for VTG.
  Decide for both whether another letter makes the number beside it
  invalid, then hold the choice with a test.
  Found 2026-12-23 in a review. [nmea-0183][draft]
  Landed: a number is a value only beside its defined field
  (ADR-0033), the name NMEA 0183 and IEC 61162-1 give a field that
  the sentence definition fixes to a constant. Seven numbers take
  the rule, the two of GGA beyond what the card named: the heading
  of HDT with `T`; the courses of VTG with `T` and `M` and its
  speeds with `N` and `K`; the altitude and the geoid separation of
  GGA with `M`. Beside another single byte the number is
  `Invalid(Undefined(RawCode(byte)))`, and beside an empty field or
  one of two or more bytes `Invalid(Unparsable)`. The letter is
  taken in either case and judged before the number. An empty
  number is not available whatever stands beside it: `,,T` and both
  fields empty are ordinary traffic, so the two are not a paired
  field. Each letter qualifies the number before it alone. The
  decoder does not convert an altitude beside `F` and does not
  follow letters that stand in another order. A missing field stays
  `NotEnoughFields`, a VTG without letters included. Of 59,201
  lines of HDT, VTG and GGA from public logs and samples, none has
  another letter or a number with none but four lines of one log
  with spliced sentences. The editions read are v3.01 and 2007.
  gpsd and OpenCPN read none of these letters, by their source.
  Tests hold each rule and each of the seven fields; a mutant of
  either fails the test named for it. `with_defined_field` is the
  reader. The changelogs of the crate and of the bindings have the
  change under Changed (BREAKING); the migration guide has a
  section; the seven field docs state the rule; the glossary has
  **Defined field**. Not done: no option reads such text. Opened
  from the count: "Settle whether a GGA of 13 fields decodes".
- [x] Settle whether an angle beyond its range is a value **DONE 2026-12-23**
  The decoders of marlin-nmea-0183 check the range of a latitude, a
  longitude, a UTC time and a date, and of no angle: a heading or a
  course of `999` and a deviation or variation of `999,E` are values
  (read, not run). The standard gives the HDG and RMC fields no
  range; one receiver manual gives a variation 000.0 to 180.0, and
  gpsd rejects an HDG variation beyond 360. Decide for heading,
  course, deviation and variation together which text is
  `Invalid(Unparsable)`, then hold each bound with a test.
  Found 2026-12-21 in a grilling round. [nmea-0183][draft]
  Landed: an angle is read within the range of its quantity
  (ADR-0032). A heading, a course or a bearing is a value from 0 to
  360, both ends included, in nine fields: the heading of HDT and of
  HDG, the course of RMC, both courses of VTG, the bearing and the
  course of TTM, and the heading of both PRDID dialects. A deviation
  or a variation is a value with a magnitude up to 180, in the three
  pairs of HDG and RMC. A number outside is `Invalid(Unparsable)`.
  NMEA 0183 v3.01 and IEC 61162-1:2007 give these fields no range;
  the bounds are those of the quantity, as 90 is that of a latitude.
  A number beyond them has two readings, an angle or a mark for "no
  data", which the reader picked in a value state: a capture of a
  Caterpillar MS352 has `999.9000,E` as the variation of every RMC.
  360 is a value and stays 360, since a sender that rounds 359.96
  writes it; a day of VTG of one survey ship has it in 30 lines of
  86,400. That differs from marlin-ais and from the minutes of a
  latitude, and the ADR says why. The rule reads the number, so
  `-0.0` and `+12.5` are values; `-0.5`, a heading by a test until
  now, is invalid. Of fifteen parsers read, fourteen pass every
  number, and gpsd checks 0 to 360 on HDT and HDG. No sender is
  known to write a heading, a course or a bearing outside the range.
  The pitch and roll of PRDID and PSXN take no bound, and tests hold
  that. Tests hold each bound and each of the nine fields; a mutant
  of either fails the test named for it. `angle_360` is the reader
  of the nine, and `signed_ew` has the bound of the pairs. The
  changelogs of the crate and of the bindings have the change under
  Changed (BREAKING); the migration guide has a section; the twelve
  field docs state their range; the glossary has **Range failure**.
  No option reads a number outside the range.
- [x] Add an option that reads an angle beyond its range **CANCELLED 2026-12-23** no consumer has a sender that needs it; reopen when one reports a sender whose heading, course, bearing, deviation or variation the reader rejects
  The readers of marlin-nmea-0183 take a heading, a course or a
  bearing from 0 to 360 and a deviation or a variation with a
  magnitude up to 180 (ADR-0032), and `DecodeOptions` has nothing
  that loosens either. Text known to be outside: `999.9000,E` as the
  RMC variation of a Caterpillar MS352, `244.00,E` in one HDG of a
  SeaTalk router, and a PRDID heading of `366.91` in an example of
  the documentation of SBG. None is an angle a consumer has asked
  for. A caller that must read such text has it in
  `RawSentence::fields`.
- [x] Bound the pitch and roll of PRDID and PSXN **CANCELLED 2026-12-23** no source gives a range; reopen when a consumer reports a pitch or a roll no vessel can have
  The pitch and roll of both PRDID dialects and the direct roll and
  pitch of PSXN take any number: `999` and `-181` are values, held
  by tests. The manuals read for PRDID and for PSXN state no range
  for them. One effect to know when this reopens: a direct PSXN
  pitch beyond 90° turns the sign of a roll recovered from a sine.
  Under `sphx1`, a roll sine of 0.5 with a pitch of 180 gives a roll
  of -30° (run 2026-12-21), and a test of `psxn.rs` decodes at a
  pitch of 90.01° on purpose.
- [x] Settle whether a magnitude paired with E or W may carry a sign **DONE 2026-12-21**
  `signed_ew` of marlin-nmea-0183 (`util.rs`) reads the magnitude of
  an HDG deviation or variation, and of an RMC magnetic variation, as
  any numeric text and then applies the letter. `-3.1,W` reads as
  +3.1° and `+3.1,W` as -3.1°: the sign and the letter both turn the
  value. The standard gives the field a letter for the direction.
  Decide whether a signed magnitude is `Invalid(Unparsable)`, as it
  is for a latitude, then hold the choice with a test.
  Measured 2026-12-20. [nmea-0183][draft]
  Landed: the magnitude of a paired field has no sign. One that
  starts with `-` or `+` is `Invalid(Unparsable)` in the deviation
  and variation of HDG and in the magnetic variation of RMC, as it
  already was in a latitude or longitude. NMEA 0183 v3.01 and IEC
  61162-1:2007 let any number carry a minus, give the direction of
  these fields to the letter and say nothing of a minus beside one,
  so `-3.1,W` has two readings: 3.1° west said twice, or 3.1° east
  with both applied, which the reader picked. That is the case the
  rule against guessing at a wire format guards. A plus has one
  reading and is invalid all the same: the standard never writes it,
  and "no sign" is one rule. Of twelve code paths read in other
  parsers, nine apply both; gpsd rejects a negative HDG magnitude by
  a range check. The check sits in `paired`, so every pair has it;
  the letter is still judged first, and `-3.1,X` reports the letter.
  Cost: the HDG of `signalk-to-nmea0183` before 2026-04-16 has every
  westerly variation as `-5.73,E`, which read as the value meant and
  is now invalid. No hardware was found that writes a sign. Tests
  hold each rule, and a mutant of the reader without a rule fails
  the test named for it. The glossary says the magnitude carries no
  sign of its own. The changelogs of the crate and of the bindings
  have the change under Changed (BREAKING), and the migration guide
  has a section. Not changed: `number`, where `+12.5` and `-0.5` have
  one reading and stay values; the docs of the three public fields;
  the range of the magnitude, which has a card of its own. No ADR: a
  looser reader later breaks no one.
- [x] Add an option that reads a signed magnitude of a paired field **CANCELLED 2026-12-21** no consumer has a sender that needs it; reopen when one reports a sender whose deviation or variation the reader rejects
  The reader of a paired field of marlin-nmea-0183 takes a magnitude
  with no sign only, and `DecodeOptions` has nothing that loosens it.
  One sender is known to write a sign: the HDG encoder of
  `signalk-to-nmea0183` from 2018-05-08 to its fix of 2026-04-16
  (issue 147, pull 148), which writes every westerly variation with
  a minus and the letter `E`, in the fields of the deviation
  (`$IIHDG,28.65,-5.73,E,,`). It loses the field, as
  `Invalid(Unparsable)`. An option would have to say what the sender
  writes, as `PsxnLayout` does: for this one the sign carries the
  direction and the letter does not. Found 2026-12-21 in a grilling
  round. [nmea-0183]
- [x] Settle what a latitude or longitude must look like to be read **DONE 2026-12-20**
  The coordinate reader of marlin-nmea-0183 (`util.rs`) checks the
  range of the result and nothing of the text. `4875.000,N` reads as
  49.25° (75 minutes), `7.5,E` as 0.125° and `+4807.038,N` as 48.117°.
  The standard fixes two digits of minutes and two (latitude) or
  three (longitude) of degrees, and gives the field no sign. Decide
  which of these is `Invalid(Unparsable)`, then hold each with a
  test. Measured 2026-12-19. [nmea-0183][draft]
  Landed: only the form of the standard is read, and any other text
  is `Invalid(Unparsable)`. A latitude has exactly two digits of
  degrees and a longitude three, then two digits of minutes below 60,
  then an optional decimal point and a fraction of any number of
  digits, with no sign. So `7.5,E`, `807.038,N`, `1131.000,E`,
  `04807.038,N`, `+4807.038,N`, `4875.000,N` and `4860.000,N` are
  invalid; `4807,N` and `4807.,N` stay values. NMEA 0183 v3.01 and
  IEC 61162-1:2007 fix the digit counts "to maintain fixed length",
  omit the sign of a positive value and make the point and fraction
  optional; they give minutes no range. The widths are exact because
  nothing else tells degrees and minutes from decimal degrees:
  `48.1173,N` has two readings and was read as 48 minutes. That is
  the case the rule against guessing at a wire format guards, where
  the decimal point with no fraction had one reading. Minutes of
  exactly 60 have one reading too, and two software senders write
  them when a rounding carries; they are invalid all the same, so
  that the rule stays one rule. The minutes are judged by their
  digits: text below 60 whose nearest `f64` is 60 is a value. Of ten
  other parsers read, most split by arithmetic and take every such
  text; only marnav and the unreleased Rust `nmea` reject minutes of
  60, and only the latter holds the digit counts. Degrees and minutes
  are each read from their own digits, so a value can differ in its
  last place (`4807.038,N` was 48.11729999999999 and is 48.1173); the
  golden files of the Python bindings moved with it. Tests hold each
  rule, and a mutant of the reader without a rule fails the test
  named for it. The changelogs of the crate and of the bindings have
  the change under Changed (BREAKING), and the migration guide has a
  section. Not changed: the docs of the eight public fields, which
  say what the value is; `number` and `signed_ew`, the latter with a
  card of its own. No ADR: a looser reader later breaks no one.
- [x] Add an option that reads a coordinate outside the standard's form **CANCELLED 2026-12-20** no consumer has a sender that needs it; reopen when one reports a sender whose coordinates the reader rejects
  The coordinate reader of marlin-nmea-0183 takes the form of the
  standard only, and `DecodeOptions` has nothing that loosens it.
  Senders known to write another form: the Baofeng DM-32UV with
  firmware 01.L01.048, which drops the leading zeros of the degrees
  (`742.1234,E`, M7OCM/DM-32UV pull 20); a proprietary converter that
  writes three digits of degrees for a latitude (`02348.3822990,S`,
  pynmeagps issue 37); the NMEA 2000 converter of canboat until
  2026-11-18, with both faults (pull 1224); and `nmeaout` of
  MAVProxy, which writes `3560.00000` for 36° when a rounding carries
  (pull 1778). Each loses the field, as `Invalid(Unparsable)`. An
  option would have to say what the sender writes, as `PsxnLayout`
  does, since text without its leading zeros cannot be told from
  decimal degrees. Found 2026-12-20 in a grilling round. [nmea-0183]
- [x] Settle the form that the error of a UTC time names **DONE 2026-12-20**
  `utc_time.rs` writes the form of a UTC time two ways: `hhmmss[.ss]`
  in the docs of the module, of `UtcTime` and of its `from_str`, and
  `hhmmss[.sss]` in the `Display` of `ParseUtcTimeError` and in the
  doc of that error. A test pins the text, so a new text is a Changed
  entry in the changelog. Decide whether the text takes `hhmmss[.ss]`
  or stays, then align the doc of the error with it.
  Found 2026-12-19 in a review. [nmea-0183][draft]
  Landed: the text takes `hhmmss[.ss]`, and so does the doc of the
  error. The standard gives the field as `hhmmss.ss`, with the point
  and the fraction optional and the fraction of any number of
  digits; the brackets are the notation of this crate for the
  optional part, and `.sss` claimed a width that neither the standard
  nor the parser has. Only that token changed: the error stays a
  unit struct, and its text names no range and no cause, as the text
  of `ParseUtcDateError` names none. The pinned test holds the new
  text, and the changelog has the entry under Changed. Not changed:
  the entry of 0.3.0 in the changelog, which was true of that
  release, and the sentence templates of TTM and TLL, which quote the
  bare `hhmmss.ss` of the standard.
- [x] Settle whether a UTC time with a dot and no fraction is rejected **DONE 2026-12-19**
  `123519.` parses as a `UtcTime` of 0 ms, and such a field can
  arrive in a sentence. The doc of `from_str` gives `hhmmss` or
  `hhmmss.fff`. Strict by default would make it an error; a talker
  that pads the field this way would then lose its time. Decide,
  then hold the choice with a test and say it in the doc.
  Found 2026-12-19 in a review. [nmea-0183][draft]
  Landed: it is not rejected, and nothing changes in what is read.
  The rule covers every field that may carry a fraction, a time, a
  number, a latitude and a longitude: a decimal point with digits
  before it and none after it reads as no fraction. An integer field
  carries none, and is invalid with a decimal point in it. The field
  definitions of the standard make the point and the fraction
  optional and say nothing of a point alone, and its sample
  sentences, given as correctly constructed, write a course of
  `275.`. The text has one reading, so the rule that a decoder does
  not guess at an ambiguous wire format has nothing to guard here.
  Six of seven other parsers read `123519.` as a zero fraction (read
  from source, not run), and no report of a device that writes a
  time this way was found. Tests hold the rule for a time, a number
  and a latitude, and the integer case; the docs of `UtcTime` and of
  the numeric text say it, and the changelog has it under Fixed.
- [x] Give six test modules the allow block of four lints **CANCELLED 2026-12-19** a shorter block allows less; a module takes the whole block when a test in it needs the lint it lacks
  Five test modules of marlin-nmea-envelope (`lib.rs`, `line.rs`,
  `tag_block.rs`, `sentence.rs`, `grouping.rs`) and that of
  `reassembly.rs` in marlin-ais allow `unwrap_used`, `expect_used`
  and `panic`, where 44 others also allow `indexing_slicing`. Left
  as they are: the shorter block allows less, and nothing fails.
  Found 2026-12-19 in a review. [crates]
- [x] Settle whether clippy::string_slice guards the slices of a str **DONE 2026-12-19**
  `indexing_slicing`, denied in the workspace, does not read a slice
  of a `str`, which panics off a character boundary or past the end.
  `clippy::string_slice` does. Its only hits in the library crates
  are seven lines in the `from_str` of `UtcTime` and of `UtcDate`
  (`utc_time.rs`), each safe after a check for six ASCII digits or a
  `find('.')`. Denying it means an expect with a reason on those
  lines, or a rewrite with `get(..)`. Found 2026-12-19 in a review.
  [crates][draft]
  Landed: it does, for the range form. `string_slice` is denied in the
  lint table of the workspace and in that of the Python bindings; the
  fuzz crate has no table. The bindings never had a hit, and the
  workspace has none left to mark, because the two `from_str` no
  longer slice: each matches the six bytes against a pattern and
  reads a pair with `two_digits`, which is the digit check. That
  check had no test: with it gone every test passed, multi-byte text
  panicked a slice and `+12345` read as 01:23:45. Tests hold it now,
  for a sign, for every ASCII byte that is no digit in each of the
  six places, and for multi-byte text. A test module names the lint in
  its allow only when one of its slices fires it. The lint does not
  read `String::truncate` or `str::split_at`; the three calls of
  `truncate` on non-test code take their length from a trim of the
  same string.
- [x] Drop the allows of cast_possible_truncation that suppress nothing **DONE 2026-12-19**
  Thirteen `#[allow(clippy::cast_possible_truncation)]` stand in the
  non-test code of marlin-ais: one on each of six body decoders, four
  in `static_data_b.rs`, one in `shared_types.rs` and two in
  `message.rs`. Every cast under them follows a mask, which clippy
  reads: it passes with all thirteen deleted, and fails on a cast
  with no mask. An allow over a whole function lets a later unmasked
  cast through. Delete them, and look for the same in the other
  crates. Measured 2026-12-19 in a review, clippy 0.1.100.
  [ais][ready]
  Landed: 24 entries went, not thirteen. Fifteen stood on the non-test
  code of marlin-ais: the thirteen, and the entry in the allows of
  `whole_u16` and `whole_u8`, which keep `cast_sign_loss`. One stood
  on `ber_oid_encode` in marlin-klv, and eight in test code, where an
  entry of `cast_possible_wrap` went with them. The fourteen cast
  allows on non-test code that still suppress something are
  `#[expect]` with a `reason`, so clippy fails when one stops:
  `decode_rate_of_turn`, `whole_u16`, `whole_u8`, `tenths`, `degrees`,
  the two in `BitReader::i`, `ber_encode_len` and the six encoders of
  `scale.rs`. The dead ones were found by turning every allow into an
  expect and reading the expectations that clippy reports unfulfilled,
  which also named two allows of `indexing_slicing` over the slices of
  a str in `utc_time.rs` and one of `should_implement_trait` in the
  bindings; they went. Not landed: the other allows on
  non-test code, under "Replace lint allows with expect and a reason",
  and the allows of `dead_code` on the fixture modules, a card too.
- [x] Skip the prefix of an AIS message through one helper **CANCELLED 2026-12-19** one line a wire field mirrors the table of the standard; reopen when a decoder gets a width of the prefix wrong
  The body decoders pass over the message type and the repeat
  indicator as `r.skip(6); r.skip(2);` in nine places, with literal
  widths, where `check_message_type` uses `MSG_TYPE_BITS` and no
  constant holds the width of the repeat indicator. One helper beside
  `check_message_type` would hold both. Left as it is: the widths are
  those of ITU-R M.1371 and do not change, and each line names its
  field. Found 2026-12-19 in a review. [ais]
- [x] Give marlin_ais::BitReader a skip, so a Python read is O(1) **DONE 2026-12-19**
  The Python `BitReader` builds a Rust reader for every read and
  fast-forwards it to its cursor by reading: the Rust type borrows the
  bytes and has no way to move its cursor. So a read costs time in
  proportion to the cursor, and the cursor has no bound: it runs past
  the end of the payload, and the loop runs with it: a read after
  `string(10**10)` took 0.2 s, so after `string(10**15)` about 6 hours.
  A `BitReader::skip(bits)`, or a constructor at an offset, makes a read
  O(1) and lets the cost sentence leave `help(BitReader)`. It adds to
  the public API of marlin-ais: decide the name, and whether the
  cursor stops at the end. Found 2026-12-18 in a review. [ais][draft]
  Landed: `BitReader::skip(n)` moves the cursor by the whole `n`, past
  the end and above 64 bits, and `BitReader::position()` reports the
  cursor; ADR-0007 states the rule of the cursor. The Python class
  builds a reader at its cursor with a skip, takes the cursor back
  from `position()` and repeats none of that arithmetic, and has a
  `skip` and a `position` of its own. A read costs the same at any
  cursor: a payload of a million bits, read 8 bits at a time, took
  40 s and takes 0.01 s. A read after `string(10**10)` took 0.76 s on
  the commit before, not the 0.2 s above, which was measured before
  the fix of the 64-bit read. The body decoders skip the 30 fields
  they read and dropped. The fuzz target skips too, and holds
  `position()` and `remaining()` after every operation. Not landed:
  the cursor does not stop at the end; the `repr` of the Python class
  still says `cursor=`; no timeout holds the Python test of the cost,
  which hangs if a read walks to the cursor again.
- [x] Stop BitReader::u(64) from panicking past the end in a debug build **DONE 2026-12-19**
  `marlin_ais::BitReader::u(64)` and `i(64)` shift a `u64` left by 64
  when the first bit is at or past the end. With overflow checks
  `BitReader::new(&[], 0).u(64)` panics; in release it returns 0.
  ADR-0007 and `docs/architecture.md` say that no read panics. The
  Python `BitReader` fast-forwards with `u(64)`, so a debug build of
  the bindings panics on a read 64 bits past the end; the wheel is a
  release build. The fuzz target gives a width of 63 at most, though
  its header says widths above 64 are read: widen it with the fix.
  Found 2026-12-18 in a review. [ais][ready]
  Landed: `u` counts the bits that come before the end, reads those and
  shifts once for the rest, which it skips when no bit was read; the
  end is one private method that `string` calls too. Five unit tests
  hold the 64-bit read at the end, from both sides. An op of the fuzz
  target is two bytes, the second a width of 0 to 255, and a `u` or an
  `i` that starts at or past the end must be 0; its seeds are
  hand-curated for that format, beside the input the widened target
  found on the old code. The docs of `u` and of `remaining()` say that
  a buffer shorter than `total_bits` ends a read too. Not landed: no
  Python change and no Python test, since the wheel and `just py-dev`
  are release builds; no Python test reads 64 bits or more past the
  end. 0.4.0 alone, no 0.3.1: no body decoder reads 64 bits.
- [x] Check the buffer length in the body decoders **CANCELLED 2026-12-19** no public path hands over a buffer shorter than `total_bits`; reopen when one does, or a caller reports a decoded zero
  A public body decoder, such as `decode_position_report_a`, checks its
  minimum length against `total_bits` alone. Given a buffer that holds
  fewer bits than `total_bits`, it decodes the fields past the buffer
  as zero values: `decode_position_report_a(&[0x04], 168)` is `Ok` with
  a latitude and a longitude of 0.0, where `docs/architecture.md` says
  a short payload never yields a fabricated zero. Left as it is:
  `armor::decode` and the reassembler hand over a pair that agrees, so
  only a caller that builds a pair by hand meets it, and the docs of
  `BitReader` say where a read ends. Found 2026-12-19 in a review.
  [ais]
- [x] Give the publish job of the bindings a GitHub environment **DONE 2026-12-19**
  The `publish` job of `python-bindings.yml` names no environment,
  so the trusted publisher on PyPI accepts any job of that workflow,
  and a pushed `v*` tag is all that stands before the upload. PyPI
  strongly recommends one: the publisher can then be bound to the
  environment, and the environment can ask for a reviewer before the
  job starts. Add `environment: pypi` to the job, create the
  environment, and set its name on the publisher at pypi.org, which
  takes the owner of the project. Decide whether a reviewer is
  required. Found 2026-12-18 while locking the actions. [ci][draft]
  Landed: the environment `pypi` exists, with the owner as its required
  reviewer, self-review allowed and `v*` tags alone, and the job names
  it. Decided: a reviewer is required, which is one approval a release.
  An admin can still start a waiting job without the approval, the
  default of GitHub, and the only admin is the reviewer. The release
  steps say where to approve and what to do when PyPI refuses the
  upload. Not landed: the publisher at pypi.org is not bound to the
  environment, which takes the owner of the project; a card holds the
  steps. Not shown: the whole path, until the next tag.
- [x] Give each Python exception its public module as __module__ **DONE 2026-12-19**
  Every marlin exception has `__module__` `"_core"`: a traceback reads
  `_core.EnvelopeError: ...`, and `pickle.dumps` of one fails with
  "import of module '_core' failed", so a worker of `multiprocessing`
  or `concurrent.futures` cannot hand one back. The message classes
  name `marlin.nmea` and the like. Name the public module in each
  `create_exception!`: pyo3 0.27 stringifies the module expression
  (read in the macro, not built). Decide `GroupDiscardedError` and
  `PartialDiscardedError` first: `group` and `partial` are binding
  classes, and none of those pickles. Changes traceback text, so land
  it before 0.4.0. [py][draft]
  Landed: each of the twelve names the module that exports it, so a
  traceback reads `marlin.envelope.EnvelopeError: ...` and an exception
  pickles with its attributes; a worker process hands one back to its
  parent. Decided for the two discard errors: named like the rest, and
  one that the bindings raise still does not pickle, which its docstring
  says. `pickle` carries no `__cause__`, so the `EnvelopeError` behind
  an `AisError` stays in the worker. Tests hold the module of each and
  the pickling; nothing asserts that the two fail. Not landed: the
  pickling of binding classes, which has a card.
- [x] Decide whether the sdist job of the bindings keeps its cache **DONE 2026-12-19**
  The `sdist` job of `python-bindings.yml` runs `Swatinem/rust-cache`
  and compiles nothing: `cargo metadata` and `maturin sdist` fetch the
  crates and stop there. The cache keeps `./target`, which that job
  never fills. Take the step out, or point it at what the job fetches.
  The `test` job was pointed at `bindings/python/target` on 2026-12-19,
  with one entry for each Python version; a second run of it has yet
  to show the build restored. [ci][ready]
  Landed: the step is out. The job checks the lockfile and packs the
  sources, and fetches some twenty small crates for that. Not shown: a
  second run of the `test` job that restores its build.
- [x] Move the Python matrix of the bindings to 3.15 **DONE 2026-12-19**
  The matrix of `python-bindings.yml` and `py_matrix` of the `justfile`
  are 3.10 and 3.14, the classifiers of `pyproject.toml` stop at 3.14,
  and the README says "3.10 through 3.14+". Python 3.15.0 is out. Move
  the upper version in the four places and see that the abi3 wheel
  imports and passes there. Found 2026-12-19 in a review. [py][ready]
  Landed: the test matrix, `py_matrix`, the classifiers and the README
  name 3.15. The first run there was the run of the pull request:
  the tests, mypy, pyright and stubtest pass on 3.15.3. The wheels are
  built and imported on 3.12, as before. `just py-ci-all` needs a
  `python3.15` from now on.
- [x] Make the MSRV job of ci.yml call just msrv **DONE 2026-12-19**
  The `msrv` job of `ci.yml` spells out the two `cargo build` lines
  that the `msrv` recipe holds, so one can change without the other.
  The bindings workflow calls its recipes (`just py-ci`,
  `just py-msrv`) so that the two cannot diverge. Install `just` in the
  job and call the recipe. Found 2026-12-19 in the move to pyo3 0.30.
  [ci][ready]
  Landed: the job installs `just` and Rust 1.82 and calls the recipe,
  which names the toolchain itself.
- [x] Track the bindings lockfile so wheels resolve like a local build **DONE 2026-12-19**
  `bindings/python/Cargo.lock` is ignored, so every wheel and the sdist
  resolve PyO3 and the rest fresh (it cost a build during the 0.3.0 release;
  the cause was rustc). They are release artifacts: CI leaves `cargo-fuzz`
  unpinned because it is not one, and the workspace lockfile is tracked.
  Tracking it changes the policy stated in the bindings `.gitignore`, so
  decide before the next release. [py][draft]
  Landed: `bindings/python/Cargo.lock` is tracked, and `locked = true`
  under `[tool.maturin]` makes each build that maturin compiles refuse
  a file that does not match: the tests, each wheel and a build from
  the sdist. `maturin sdist` does not refuse one, so its job checks the
  file first. `py-lint` and `py-msrv` call cargo directly and pass
  `--locked`. The release steps run `cargo update` in the bindings
  before the gate. The card was wrong on one point: the sdist did carry
  a lockfile, which maturin wrote into it, resolved in the sdist job.
  What no build had was one set for all: each wheel job and the sdist
  job resolved on their own. Not landed: nothing proposes a newer
  version between two releases; a card asks whether Dependabot should.
- [x] Move the bindings to a pyo3 without the two open advisories **DONE 2026-12-19**
  `bindings/python` builds on pyo3 0.27.2, and two advisories of
  2026-06-12 cover every version below 0.29.0: GHSA-36hh-v3qg-5jq4
  (high, an out-of-bounds read in `nth` and `nth_back` of the list
  and tuple iterators) and GHSA-chgr-c6px-7xpp (medium, no `Sync`
  bound on `PyCFunction::new_closure`). The source of the bindings
  calls neither, so no wheel is known to be at risk; the alerts stay
  open and marlin-py 0.3.0 was built on 0.27. pyo3 0.29 needs Rust
  1.83 and the bindings declare 1.82: decide the new minimum first.
  The security update of Dependabot failed. Found 2026-12-19 when
  the alerts were turned on. [py][draft]
  Landed: the bindings build on pyo3 0.30 and not on 0.29, because no
  fix went into an older series and 0.29 has a fault of its own in
  every module function. 0.30 needs Rust 1.85, which the bindings now
  declare; the workspace crates stay at 1.82. A job and `just py-msrv`
  build the bindings with that version, where nothing built them with
  the old one. The module says `gil_used = true`, so it behaves on a
  free-threaded Python as it did. 27 classes say `from_py_object`. The
  `TypeError` of a wrong argument has the wording of pyo3 0.30, and on
  Python 3.10 it no longer names the argument; the changelog and the
  migration guide say so. The wheel job imports each wheel that it can
  load. It ships with 0.4.0; there is no 0.3.1. Not landed: the
  `extension-module` feature, the free-threaded build and the MSRV job
  of `ci.yml` each have a card. Not shown: the aarch64 wheel and the
  x86_64 half of the macOS wheel are never loaded.
- [x] Decide whether the workflows pin their actions to a commit **DONE 2026-12-19**
  Both workflows run every action by a tag or a branch that its owner
  can move: ten actions, among them `PyO3/maturin-action@v1`, which
  builds the wheels, and `pypa/gh-action-pypi-publish@release/v1`,
  which uploads them. A moved tag there could change what reaches
  PyPI. A pin to a commit goes stale with no updater, and the
  repository has none (no Dependabot, no Renovate). Choose: pin all
  ten with an updater, pin the jobs of the publish path only, or
  accept it. `dtolnay/rust-toolchain` names the toolchain by its
  branch, so a pin there needs the `toolchain` input. Found
  2026-12-18 in a review of the release check job. [ci][draft]
  Landed: decided for every action, with a workflow dependency
  lockfile and not a commit in each `uses:` line. Each action is
  written by its full version tag, `.github/workflows/actions.lock`
  holds its commit and that of an action inside it, and the runner
  refuses a run that disagrees. `dtolnay/rust-toolchain` and
  `extractions/setup-just` are gone: a `rustup` step and
  `taiki-e/install-action` do their work. That leaves eight actions,
  and a ninth that verifies the lockfile in the new `lockfile` job of
  CI. Dependabot proposes the newer versions once a month, in one
  pull request, none under a week old; its alerts and security
  updates are on. Not landed: nothing holds the image of the action
  that uploads or what the actions fetch at run time, and the publish
  job has no environment; each has a card. The first pull request of
  Dependabot moved the tags and the lockfile together. Not shown yet:
  the upload under the lockfile, which the next release shows.
- [x] Give the scripts of the workspace a test harness of their own **CANCELLED 2026-12-18** two scripts have tests and both gate the bindings; reopen when a script test must run in `just ci`, or a third script gets tests
  The tests of `scripts/pin_readme_links.py` and of
  `scripts/check_release.py` live in `bindings/python/tests/unit/`,
  the only pytest harness of the repository, and load each script by
  its path. They run in `just py-ci` and in the `test` job of the
  Python bindings workflow, never in `just ci`, though
  `check_release.py` belongs to the whole suite. `check_todo.py`,
  `check_commits.py` and `check_doc_width.py` have no test. Left as
  it is: both tested scripts decide what reaches PyPI, the job that
  publishes needs the job that runs their tests, and a harness under
  `scripts/` would bring a Python setup into the Rust CI for two
  files. Found 2026-12-18 while holding the release check with
  tests. [ci]
- [x] Fail the PyPI publish when the tag is not the version **DONE 2026-12-18**
  The publish job of `python-bindings.yml` runs on any `v*` tag and
  never compares it with the version in `pyproject.toml`. The links
  of the README are pinned to `v` plus that version, so a tag that
  differs publishes a page with dead links, on top of a version
  that the tag does not name. Add a step that fails before the
  upload when `github.ref_name` is not `v<version>`. Found
  2026-12-18 while pinning the links of the README. [ci][ready]
  Landed: the tag run of the Python bindings workflow has a job,
  `release-check`, that `publish` needs. It runs
  `scripts/check_release.py --tag` with the name of the tag, so the
  tagged tree passes every rule of that script and the tag is `v` and
  the version of the workspace, which the script holds
  `pyproject.toml` to. A tag run that fails there uploads nothing.
  The semver comparison of `just release-check` does not run on a
  tag. The job may read the repository and nothing else, and it takes
  the name of the tag from the environment. The trigger stays `v*`,
  so a tag such as `v0.4` gives a red run and not a release that
  silently did not happen. Tests hold the rules of the script, which
  had none: each version field, the shape of each CHANGELOG, the tag,
  the exit codes and the arguments. One more holds the lines of the
  workflow that the rule rests on. `docs/release.md` names the rule,
  has the script run before the push of the tag, and says what to do
  after a run that failed there.
  Wider than the card: the tag is held to every rule of the script
  and not to `pyproject.toml` alone. So a tag on a tree with entries
  under `[Unreleased]` fails, and the crates are covered too, which
  are published by hand from the tagged checkout once its run is
  green.
  Turned down: a step in `publish`, which would run code of the
  repository in the job that holds the permission to upload; a
  comparison with the version in the built files; a narrower trigger.
  Not landed: a pre-release version, which the script does not
  support; a check of where the tag stands (on `main`, on a commit
  whose Rust CI is green), which the release order has done by hand.
  A tag on a commit older than this change runs the workflow of that
  commit, which has no such job.
- [x] Make the links of the README of the bindings resolve on PyPI **DONE 2026-12-18**
  `bindings/python/pyproject.toml` publishes `README.md` as the page
  of the package, and PyPI resolves no relative link. Six are
  relative: two to `GUIDE.md#ais-only-typed-aismessage` and four to
  the crates under `../../crates/`. Decide between absolute URLs to
  the repository, on `main` or on the tag of the release, and a
  rewrite at build time, then check the rendered page. Found
  2026-12-18 in a review. [py][draft]
  Landed: a rewrite at build time, on the tag. The README keeps its
  relative links, which GitHub resolves on every branch and tag.
  `scripts/pin_readme_links.py` points each one at the tag of the
  version in `pyproject.toml`, as a `blob` address for a file and a
  `tree` address for a directory, with the fragment kept, and fails
  on a path that does not exist or that leaves the repository. It
  pins an inline link only, and fails on a relative address in an
  image, a reference definition or an HTML tag. The `build` and
  `sdist` jobs of the Python bindings workflow run it before the
  build, on each run of the workflow, and then fail on a relative
  link in the metadata of a wheel or of the sdist. A test holds the
  rewrite, that check, the exit codes, the README as pinned to the
  tag of the version, and the heading that a fragment of a README
  link names. `docs/release.md` names the rewrite and has the links
  of the page opened after a release.
  Turned down: absolute links to `main` in the README, which send the
  reader of a release to the guide of a later one. Not landed: the
  page of 0.3.0 cannot change, so the links open from the next
  release on.
- [x] Show in the guide how to read an Other body with BitReader **DONE 2026-12-18**
  `GUIDE.md` of the bindings says that a message type the bindings do
  not decode has an `Other` body with the payload in `raw_payload`,
  and stops there. Neither it nor the README names `BitReader`, so a
  reader is not told how to read such a payload. Add a short example:
  `BitReader(body.raw_payload, body.total_bits)`, a few reads of a
  message type that is not decoded, and the two rules a caller needs:
  a width of 64 at most, and zeros past the end. Found 2026-12-18 in
  a review. [py][ready]
  Landed: the guide of the bindings reads the start of a Type 4, the
  base station report, from an `Other` body, after a check that the
  payload has the 168 bits of the layout: an `Other` body can be of
  any length, and a read past its end returns zeros. Five rules follow
  the example: the reader starts at the message type, a width is 64 at
  most, zeros past the end, the integer comes as sent with the scale
  and the not-available codes left to the caller, and `string` keeps
  the `@` padding. The paragraph on `Other` names `total_bits` and the
  Type 24 with a reserved part number, and the README points to the
  example. A test makes the reads of the example on the Type 4 sample
  of gpsd, and a second reads a Type 4 cut to 38 bits, with fill bits:
  its `total_bits` is 38 and the reads past the MMSI return zeros. The
  card "Decode AIS Types 4 and 27, and binary Types 6 and 8" says that
  the example and its test move to another message type then. The
  changelog has a Fixed entry for the Type 24 clause, as it has for
  the docstring of `Other`, and none for the example: there the guide
  left the reader out, it did not disagree with the runtime.
- [x] Stop a BitReader read above 64 bits from skipping bits in Python **DONE 2026-12-18**
  `marlin_ais::BitReader::u(n)` reads at most 64 bits. The `u(n)` and
  `i(n)` of the Python `BitReader` then advance their own cursor by
  `n`: on 104 one-bits `u(100)` returns 64 ones and leaves the cursor
  at 100, so 36 bits are passed over unread and nothing says so.
  Raise `ValueError` for `n` above 64, or advance by what was read:
  decide which, and say it in the two docstrings. Reproduced
  2026-12-18 in a review. [py][ready]
  Landed: `u(n)` and `i(n)` of the Python `BitReader` raise
  `ValueError` for `n` above 64, with "n must be at most 64, got 100",
  before anything is read, so the cursor stays where it was. `u(0)`,
  `b()`, `string()` and the `OverflowError` of a number that is no
  `usize` are as they were. Turned down: advancing by the 64 bits
  read, which still truncates and says nothing, and reading every bit
  into a Python `int`, which nobody has asked for and which an error
  leaves open. `marlin_ais::BitReader` keeps its clamp: it reads 64
  bits and advances by 64, so it skips nothing. A breaking change in
  the changelog of the bindings and in the migration guide.
- [x] Bound what BitReader::string allocates for a huge count **DONE 2026-12-18**
  `marlin_ais::BitReader::string(chars)` calls
  `String::with_capacity(chars)` and then pushes `chars` characters,
  reading zeros past the end. Nothing bounds `chars`, so a count far
  past the payload aborts the process on the failed allocation: from
  Python, `BitReader(b"", 0).string(10**15)` ends the interpreter with
  a core dump that no `except` catches. The decoders pass constants,
  so only a direct caller reaches it. Decide first what a count past
  the end gives: an error, or the characters the payload has. A cap on
  the capacity alone leaves the loop. Found 2026-12-18. [ais][draft]
  Landed: `string` stops at the end of the payload. It has a character
  for each 6-bit group that starts before the end, so a read past the
  end is shorter than `chars`, where it was padded with `@`. A group
  the end cuts is kept, with zeros for its missing bits, so the result
  padded with `@` is what it was. The end is `total_bits` or the end
  of the buffer, whichever comes first, computed in `string` alone:
  `new` and `remaining()` are as they were. The cursor advances by
  `chars` × 6 bits, as it did. Turned down: a clamp on the count, for
  which the standard has no number, and a `Result`, which ADR-0007
  turned down for every read; the ADR has a paragraph for the
  exception. The Python `BitReader.string` has no guard of its own.
  A breaking change in both changelogs and the migration guide. The
  fuzz target no longer caps the count at 32; its op-code gives 63 at
  most, so the unit tests hold the huge count. Not landed: a read
  after a huge count still loops for the length of the cursor, which
  the skip card holds.
- [x] Say property, not attribute, in the marlin.ais class docstrings **DONE 2026-12-18**
  Ten class docstrings of `marlin.ais` call a property an attribute, 20
  times, and their stub copies do too: `AidToNavigationReport`,
  `Dimensions`, `Eta`, `ExtendedPositionReportB`, `ManufacturerId`,
  `PositionReportA`, `PositionReportB`, `SarAircraftPositionReport`,
  `StaticAndVoyageA` and `StaticDataB24B`. The same word is in "The
  `body` attribute" of `GUIDE.md`, in the module docstrings of the
  `marlin.ais` and `marlin.field` stubs and in five lines of the
  unreleased changelog. "Per attribute" in a constructor sentence
  means a keyword. An error class keeps "attribute"; a dataclass
  mirror has fields. Measured 2026-12-18. [py][ready]
  Landed: the ten class docstrings and their stub copies say
  "property". A constructor sentence says "per argument" for
  `Dimensions`, `Eta` and `ManufacturerId`, which take theirs in
  position too, and "for the keyword of each field-state property"
  for the seven message classes. "Member" goes where it meant a
  property of `Dimensions`, `Eta` or `ManufacturerId`, 8 times in
  four of the docstrings. The module docstrings of the two stubs say
  "property" and no longer "getter"; "setter" stays, Python's word
  for what the example below it declares. Three doc comments for a
  Rust reader in `ais.rs` and `field.rs` say "property" too, since an
  attribute in Rust is something else, and four private comments in
  `ais.rs` say "field" for a field of a Rust struct. The guide, three
  places in `docs/architecture.md` and the five changelog lines
  follow. Not landed: the ADR-0009 citation in the `marlin.ais` stub,
  which the card for the stub module docstrings has. No test holds
  the word.
- [x] Name the value_or_bound exception in the Dataclass mirror glossary entry **CANCELLED 2026-12-18**
  The entry says a mirror "has a field for each property" of a
  binding class. A variant class of `FieldState` has properties worked
  out across its states, such as `value_or_bound`, that no mirror
  carries. Left as the general rule: the glossary says what a mirror
  is, and the module docstring of `marlin.dataclasses` and
  `test_dataclass_agreement.py` hold the exact one. Reopen if a reader
  takes the glossary line for the exact rule, or if a second kind of
  property without a field appears. Found in review 2026-12-18. [docs]
- [x] Settle field or attribute in the marlin.dataclasses module docstring **DONE 2026-12-18**
  The module docstring of `marlin.dataclasses` says that a dataclass
  mirror takes "its fields by keyword only", stores "Enum-typed
  fields" as integers and has "the same field names as its binding
  class". The glossary gives a binding class properties and a
  dataclass mirror attributes, and keeps "field" for a wire field.
  "Field" is also Python's word for what a dataclass declares, as in
  `dataclasses.fields()`. Decide whether the docstring keeps it for
  the mirror; what the binding class has is a property either way.
  Measured 2026-12-18. [py][draft]
  Landed: a dataclass mirror has fields, Python's word and the one
  the changelog, the migration notes, the guide and ADR-0030 already
  used for it. Prose names the owner, "a field of the mirror" or "its
  fields", and a field alone stays a wire field; the glossary says so
  under **Dataclass mirror** and **Property**. The module docstring
  says "property" in the two places that meant the binding class, and
  that each field of a mirror has the name of a property, which is
  what `to_dataclass` relies on. The comments and class docstrings of
  the module, two lines of the guide and four of the tests follow, and
  "member" goes from three mirror docstrings. The comment above the
  NMEA mirrors names the classes it holds for, as the stub's does. An
  error class keeps "attribute". Not landed: the name of the test
  helper `binding_fields`, which changes in a commit of its own.
- [x] Say property, not field, in the marlin.nmea class docstrings **DONE 2026-12-18**
  Ten class docstrings of `marlin.nmea` call a property a field, as in
  "Every field but `talker` is a `FieldState`": `Gga`, `Gll`, `Hdg`,
  `Rmc`, `Tll`, `Ttm`, `Vtg`, `Psxn`, `PrdidPitchRollHeading` and
  `PrdidRollPitchHeading`. A field is a wire field; what a Python
  reader has is a property. `Psxn` also says "the output shape", a
  word the glossary keeps for the Rust type of a field. Land it before
  the card for the missing stub class docstrings, which copies these
  texts word for word. Measured 2026-12-18. [py][ready]
  Landed: the ten class docstrings say "Every property"; a use of
  "field" that means a wire field stays. `Psxn` says that the message
  has the same five properties under every layout, and no longer that
  the six data fields decode into five motion quantities: they give
  `roll_deg`, `pitch_deg` and `heave_m`. `PrdidRaw` and the comment
  above `Gga` in the stub say "property" where they said "getter" and
  "attribute". The glossary has **Property**, and its **Dataclass
  mirror** entry gives a mirror an attribute for each property. Not
  landed: the ten class docstrings of `marlin.ais` that say
  "attribute", which have a card.
- [x] Make the 45 drifted stub docstrings agree with the runtime ones **DONE 2026-12-18**
  45 of the 130 stub docstrings differ from the runtime ones in words
  or in paragraphs: 37 classes, 7 methods and `marlin.klv.packets`.
  `KNOWN_DOCSTRING_DRIFT` in `tests/unit/test_stub_agreement.py` of the
  bindings names them, and the test beside it fails on any other.
  Make each pair agree and remove its entry. Neither side is right as
  a rule: 20 runtime texts say "(binding class for `X`)", which tells
  a Python reader nothing, and five stubs say "Not instantiable",
  which is true and absent at runtime. A fix is a CHANGELOG "Fixed"
  entry. Measured 2026-12-18. [py][ready]
  Landed: the Rust doc comment is the text that is written and the
  stub docstring is its copy, with no stub left short on purpose. The
  45 stubs have the runtime words, `KNOWN_DOCSTRING_DRIFT` is gone and
  the test passes on no difference. The runtime changed first where
  it was the wrong side: "binding class for `X`" left the 46 class
  docstrings that had it, no class docstring cites an ADR, no body
  class calls its fields a payload, the five sum types say "Not
  instantiable", and `PositionReportA` and `StaticAndVoyageA` give the
  over-range bound that only their stubs had. `Grouped` alone does not
  say "Construct a variant class": an answer comes from `feed`. The
  class docstring of `TagBlock` no longer describes `source`,
  `unix_time` and `fields`, nor that of `TagBlocks` its `bytes`,
  `fields` and `checksums_ok`: the property docstrings do, and the
  stub has none of those until the card for them lands.
- [x] Hold the fragment count of a discard record in a `NonZeroU8` **CANCELLED 2026-12-18** no caller branches on the bound; reopen when a caller divides by the count or tests it for 0
  `DiscardedPartial::fragments` is a `u8` documented "Never 0". A
  `NonZeroU8` would have the compiler hold that, even against a
  caller that sets the public field. It was weighed and declined: the
  count is an addend in the accounting of fragments fed, so every use
  would need `.get()`, and the twin, `DiscardedGroup`, counts with a
  `len()` that cannot follow. The `ais_reassembler` fuzz target holds
  the bound. The type is new in 0.4, so the change is free until 0.4
  ships and breaking after. [ais]
- [x] Say that a discard record counts at least one fragment **DONE 2026-12-18**
  The docs of `DiscardedPartial::fragments` give no lower bound. A
  partial holds at least its first fragment, so the count is never
  0, and the `ais_reassembler` fuzz target asserts that. The twin
  says it: `DiscardedGroup::is_empty` is documented "Never true".
  Say it in the rustdoc and in the docstring and stub of
  `marlin.ais.DiscardedPartial`; it then is a promise to callers.
  Found 2026-12-18 in a review. [ais][ready]
  Landed: the rustdoc of the field, the docstring of the Python
  class and of its `fragments` property, at runtime and in the stub,
  say "never 0". The glossary gives the reason on **Partial**, which
  opens on its first fragment, and the same on **Open group** for
  its first line. The bound is a documented one on a `u8`; no upper
  bound is promised.
- [x] Fuzz that one fed fragment queues at most one discard record **DONE 2026-12-18**
  The docs of `AisReassembler::feed_fragment` say that the queue grows
  by up to one record per fragment fed. One unit test holds it for a
  replacement with every slot full; nothing holds it on every path.
  `Tally::feed` in `fuzz/fuzz_targets/ais_reassembler.rs` drains the
  queue after each fragment: assert there that it held at most one
  record. A `tick` queues one per partial and has no such bound. Found
  2026-12-18 in a review. [ais][ready]
  Landed: `Tally::drain` returns the number of records it took and
  `Tally::feed` asserts that it is at most one, as the
  `tag_block_groups` target does for a fed line. The count of a tick
  is not checked. With the eviction moved ahead of the replacement
  in `open_partial` the target fails at the new assertion from an
  empty corpus; without the assertion it passes.
- [x] Test a replacement of the oldest partial with every slot full **CANCELLED 2026-12-18** only code that treats the oldest partial apart gets it wrong; reopen when `open_partial` gains a branch on the oldest partial
  `a_replacement_frees_the_slot_it_takes_and_evicts_nothing` replaces
  the newer of two partials. When the partial replaced is itself the
  oldest and every slot is full, no test holds that its record says
  `Replaced`: an `open_partial` that evicts first, and only when the
  oldest partial is the one on the key, passes every test (tried
  2026-12-18). It still queues one record and discards nothing else.
  The test would be `with_max_partials(1)` and a first fragment twice
  on one key. A review finding on the commit that added the test.
  [ais]
- [x] Test that a replacement with every slot full evicts nothing **DONE 2026-12-18**
  `AisReassembler` removes the partial a first fragment replaces
  before it counts the slots, so a first fragment on an open key with
  every slot full queues one `Replaced` record and no `Evicted` one.
  The docs say so and no test holds it: with the eviction moved ahead
  of the replacement in `open_partial`, every lib test passed (tried
  2026-12-18). `marlin-nmea-envelope` has the twin,
  `a_replacement_frees_the_slot_it_takes_and_evicts_nothing`. Add it
  to `reassembly.rs` with `with_max_partials(2)`. [ais][ready]
  Landed: the test of that name in `reassembly.rs` fills two slots and
  replaces the newer partial. It holds one `Replaced` record and no
  other, two partials held, and the oldest message completing. With
  the eviction moved ahead of the replacement it fails. The glossary
  entry of Replacement says that a replacement frees a slot and causes
  no eviction.
- [x] Say in the docs that number 1 is never out of order **DONE 2026-12-18**
  The glossary says that a fragment or a line numbered 1 is never out
  of order: it opens a partial or a group, and replaces one open on
  its key. These give the tests, or "a repeated one", for any number:
  `marlin-nmea-envelope` `error.rs:148`, `group.rs:82` and `:580`;
  `marlin-ais` `reassembly.rs:162` and `:193`, which leaves out the
  fragment-count test too; in `bindings/python`, `src/ais.rs:3085`,
  `src/envelope.rs:997` and `src/errors.rs:45` with their stubs, and
  `GUIDE.md:164`. Found 2026-12-17 in the review of the glossary
  entry. [docs][ready]
  Landed: each site keeps its tests and ends with the exception, as
  the glossary entry does: a first line or a first fragment is never
  out of order, and the two discard causes point to `Replaced`. None
  says that number 1 always opens a group: a first line above the line
  limit opens nothing and leaves the open group on its code.
  `AisError::ReassemblyOutOfOrder` in `marlin-ais` `error.rs`, which
  the card did not list, has the sentence too, and it and the errors
  list of `AisReassembler` now give the fragment-count test; both
  shipped in 0.3.0, so the `marlin-ais` changelog has them under
  Fixed. The module docs of the reassembler have the sentence too. The
  glossary says that the first fragment and the first line are the
  ones numbered 1. The guide's clause reads "not the one its group
  expects next", which holds for a total that differs too.
- [x] Describe the reassembly errors in the Python guide **DONE 2026-12-17**
  The guide says that an `AisParser` reassembles a message and names
  none of `ReassemblyError`, `PartialDiscardedError` and
  `DiscardedPartial`, which the README lists. Say in the AIS section
  what each is raised for, as the tagged pull has `EnvelopeGroupError`
  and `GroupDiscardedError`, with the four `cause` strings and the
  sentence that a later version can add one. [py][ready]
  Landed: the AIS section lists the two errors after the clock
  passage, with what the four `cause` strings mean for a partial, the
  limit of 16 partials and the growth sentences of the assembler
  paragraph. An example pulls with `next_message()` until `None` and
  catches the subclass first, since lenient iteration skips these
  errors and a strict `for` loop ends at the first. The tagged pull
  says it raises them too. The sentence that an `AisParser` filters
  the sentences that are not AIS now says lenient iteration does:
  `next_message()` and strict iteration raise `AisError` for one, and
  the changelog has that under Fixed.
- [x] Give the message properties a docstring **CANCELLED 2026-12-17** the name, the type and the class docstring say it; reopen when a user asks what a property means, or a range or a sentinel is in the Rust source alone
  205 properties have no docstring at runtime or in the stub: 118 of
  `marlin.ais` and 87 of `marlin.nmea`. Measured 2026-12-17. A getter
  of a message class names its unit (`speed_over_ground_kn`,
  `latitude_deg`), its type is a `FieldState`, and the class docstring
  describes the fields, so a docstring for each would restate the
  name. No review standard asks a getter for one. Not counted: the
  properties whose name does not say enough.
- [x] Say in the discard record docstrings that a cause can be added **DONE 2026-12-17**
  `marlin.envelope.DiscardCause` says "A later version can add a
  string" in the comment of the alias and in the changelog alone, and
  neither `help()` nor an editor hover on `.cause` shows a comment. A
  caller who writes an exhaustive `match` on `cause` reads the class
  docstring. `TypeTag` has its note in the `AisMessage` docstring and
  in the guide. Add the sentence to the docstrings of
  `DiscardedPartial` and `DiscardedGroup`, at runtime and in the stub,
  and to the guide where it lists the four strings. [py][ready]
  Landed: the sentence follows the four strings in the class docstring
  of both records and in the docstring of their `cause` property too,
  which is the one a hover on `.cause` shows. The guide adds that a
  new string is not a breaking change and says to end a chain or a
  `match` over the causes with a branch for one it does not name. The
  note does not say whether a new string can take discards that one of
  the four names today. The stub of `DiscardedGroup` has the class
  docstring of the runtime, which it had worded differently, and a
  docstring for `cause`, `code` and `lines`, which it had none for.
- [x] Give ReassemblyError the discard record of its partial **DONE 2026-12-17**
  A `ReassemblyError` for a discarded partial gives the cause and the
  fragment count in its message alone, so a caller that counts discards
  by cause matches strings. `GroupDiscardedError` gives its discard
  record as `group`. Bind `DiscardedPartial` and set it on the
  exception, `None` for a fragment out of order. This sets aside the
  choice of message text only, made before `GroupDiscardedError`
  existed. [py][draft]
  Landed: a discarded partial raises `marlin.ais.PartialDiscardedError`,
  a subclass of `ReassemblyError`, and not one class with `None` as the
  card said: the subclass needs no narrowing, and `except
  ReassemblyError` catches both as before. Its `partial` is a
  `marlin.ais.DiscardedPartial`: `cause` in the four strings of
  `DiscardedGroup.cause`, `fragments`, `channel` as one byte or `None`,
  and `sequential_id`. The record compares and hashes by what it holds
  and only a parser makes one. A cause the bindings do not know is the
  `RuntimeError` of an unsupported variant when the error is raised.
  The message text is unchanged. `ReassemblyError` itself is now a
  fragment out of order alone.
- [x] Give the four undocumented exceptions a docstring **DONE 2026-12-17**
  `MarlinError`, `EnvelopeError`, `AisError` and `ReassemblyError` have
  no docstring, at runtime or in a stub: `help()` and an editor show
  nothing, where the other exceptions say what raises them. Pass each
  a docstring in its `create_exception!` in
  `bindings/python/src/errors.rs` and write the same in the stub. A
  runtime change, so it takes a changelog entry. [py][ready]
  Landed: each of the four has its docstring at runtime and in its
  public stub, the same text in both; `_core.pyi` documents no
  exception and stays so. `EnvelopeError` lists its eight `variant`
  tags and who raises it; `AisError` names its kinds of fault and says
  that an envelope failure is its cause; `ReassemblyError` says when a
  fragment out of order raises twice. The `AisError` line of the README
  says the same as the docstring. No test: a guard for docstrings is
  the question of the card "Hold the Python stub docstrings to the
  runtime ones", which no longer asks for these four.
- [x] Name the enum defaults of the AIS constructors in the docstrings **DONE 2026-12-17**
  Five constructor parameters default to an enum member, which pyo3
  renders as `...`, and no docstring names it: `transmit_power`
  (`TransmitPower.HIGH`) of `PositionReportA` and `PositionReportB`,
  `ais_version` (`AisVersion.ITU1371V1`) of `StaticAndVoyageA`,
  `altitude_sensor` (`AltitudeSensor.GNSS`) of
  `SarAircraftPositionReport`, `aton_type` (`AtonType.NOT_SPECIFIED`)
  of `AidToNavigationReport`, `vdes_capabilities`
  (`VdesCapabilities.AIS_ONLY`) of `StaticDataB24B`. Each is the member
  of wire code 0. Say it in the class docstring, in the stub and the
  Rust doc comment alike. [py][ready]
  Landed: six parameters, with `transmit_power` counted once per
  class. The Rust doc comments of `StaticAndVoyageA` and
  `StaticDataB24B` named the default already, so ten sentences were
  missing: four Rust doc comments and all six stub docstrings. Each
  says the parameter defaults to `<Enum>.<MEMBER>`, the wire code 0. A
  test in `test_stub_agreement.py` builds each class with no argument
  and requires the `repr()` of the member in the runtime `__doc__` and
  in the stub docstring, for every elided `__new__` default of the
  `marlin.ais` stub. The unreleased changelog entry on the stub
  defaults says the class docstring names the member.
- [x] Give each recipe a one-line description for just --list **DONE 2026-12-17**
  `just --list` shows the last line of the comment above a recipe, so
  of 38 recipes about 24 are described by a fragment ("release.",
  "comments alone.") and 5 by nothing. The justfile's header sends the
  reader to that list. Put a `[doc("...")]` attribute with a one-line
  summary on each recipe whose comment has more than one line, and on
  the five without a comment; the long comment stays. just 1.59.0
  takes the attribute over the comment. A `just` that does not know
  `[doc]` fails to parse the file: find the version that added it and
  name it in the header. [ci]
  Landed: the count was 40 listed recipes, 25 described by a fragment
  and 5 by nothing. 26 carry a `[doc("...")]`, each one whose comment
  runs past one line, `py-setup` among them though its last line read
  well already. The five without a comment (`py-dev`, `py-build`,
  `py-test`, `py-golden-regenerate`, `py-ci-all`) take a one-line
  comment in place of the attribute the card asked for: a single line
  lists as written, as the nine that listed well do. The private
  `semver-tool-check` is not listed and takes neither. `[doc]` came
  with just 1.27.0: 1.26.0 stops at the attribute with "Unknown
  attribute `doc`", and the header names 1.27.0 as the minimum and
  states the rule. Before this the file parsed on 1.26.0. Nothing
  checks the rule: a later comment of two lines without the attribute
  lists as a fragment again.
- [x] Show the default limits as numbers in the Python signatures **DONE 2026-12-17**
  `max_line_len`, `max_open_groups`, `max_group_lines` and `max_lines`
  default to a Rust constant, which pyo3 renders as `...`: `help()` and
  the stubs show `max_line_len: int = ...` on nine parameters, and no
  docstring gives the 16 of the three group limits. Write the number in
  each pyo3 signature (4096, 16, 16), each held to its constant by a
  compile-time assert, and the same number in the stubs: stubtest
  reports a stub that differs. Not breaking. [py]
  Landed: the nine signatures write 4096 and 16, and each constructor
  body starts with a `const _: () = assert!(..);` item for each
  constant its signature writes, which fails `cargo check` when the
  constant moves. The stubs write the same numbers; 12 defaults stay
  `= ...`, each an enum member. The docstring of
  `TagBlockGroupAssembler` gives the 16 of its two limits; that of
  `AisParser` deferred to it already. A test in
  `test_stub_agreement.py` fails on an `int` parameter a stub leaves
  `= ...`, so a new limit cannot default to its constant unseen.
- [x] Run cargo-semver-checks at a release **DONE 2026-12-17**
  `just release-check` runs `cargo semver-checks --workspace` after
  the version fields are checked: against the latest version on
  crates.io it fails a release that is not breaking and holds a break
  the tool can see, and runs no check for a breaking one. A second
  recipe, `just semver-report`, runs it with `--release-type minor`
  and lists every such break since the last release; the prepare step
  of `docs/release.md` has each one read against the changelogs. The
  tool sees no changed type and no change of behaviour: say so in
  both places. Not in `just ci`: main fails it from the first breaking
  commit until the version moves. [ci]
  Landed: both recipes, with a third that fails either when the tool
  is missing and prints the install command. Run on trees prepared as
  a release: one at 0.4.0 passed with no check run, one at 0.3.1
  failed with the breaks of this cycle listed. The report on the tree
  with the discriminants in place lists the cast of
  `NavStatus::AisSartActive` as 9 to 14. `docs/release.md` has the
  prepare step read the report against the changelogs and says what
  the tool sees and what it misses: a changed type, a change of
  behaviour, and a trait impl written by hand that was removed, which
  the review measured on a copy without `From<T>` for `FieldState<T>`.
  The tool is not pinned: it follows the rustdoc JSON of the stable
  rustc. Not built: a check that it knows that format, and anything in
  `just ci`.
- [x] Give each enum that has code() its codes as discriminants **DONE 2026-12-17**
  A numeric cast of `NavStatus`, `EpfdType`, `ManoeuvreIndicator` or
  `PositioningStatus` gives the position of the variant, and a variant
  added before another moves its number: `NavStatus::AisSartActive as
  u8` was 9 in 0.3.0 and is 11, where `code()` is 14. The Python enums
  already hold the code as their integer. Give each variant of the
  five enums that have `code()` (`AtonType` too) its code as its
  discriminant, with a test that the cast equals `code()`, an ADR and
  a breaking changelog entry. A changed discriminant is breaking and
  silent, so before 0.4.0. [ais]
  Landed: every variant of `NavStatus`, `EpfdType`,
  `ManoeuvreIndicator`, `PositioningStatus` and `AtonType` has its
  code as its discriminant, and `code()` is the cast. No `#[repr]`.
  Against 0.3.0 the cast changes for every variant of `EpfdType`,
  `ManoeuvreIndicator` and `PositioningStatus` and for
  `NavStatus::AisSartActive`; a probe crate against both versions
  printed the numbers the changelog gives. ADR-0031 holds the rule.
  The other 21 public fieldless enums are left: none has `code()`. A
  new variant without a discriminant compiles, so that is checked at
  review.
- [x] Try cargo-semver-checks on the breaks of 0.4.0 **DONE 2026-12-17**
  Nothing compares the public API of a release with the one before it:
  a field added to an unmarked variant, a removed item or a changed
  signature is found by whoever reads the diff, or not at all. Run
  `cargo semver-checks` on the five crates against 0.3.0 and compare
  what it reports with the breaking entries of the changelogs. Done
  when the result is written here: a card to add it to
  `just release-check`, or why it does not fit. [crates]
  Result: version 0.52.0, with `--release-type minor` against the
  `v0.3.0` tag, reported 98 items in four crates and none in
  `marlin-field`. 96 are in a breaking changelog entry, the nine
  released variants marked `#[non_exhaustive]` among them. Two are in
  none: a numeric cast of `NavStatus::AisSartActive` went from 9 to 11
  and of `EpfdType::InternalGnss` from 8 to 12, since variants were
  added before them. It reported no changed type: none of the `f32`
  fields that are `f64`, the `ship_type` fields, or the `u8` tags that
  are `u32`, the parameter of `tag_name` among them. So it finds a
  field added to an unmarked variant and a removed item, and not a
  changed signature. Between 0.3.0 and a tree at 0.4.0 it runs no
  check, since the version allows every break; between 0.3.0 and 0.3.1
  it runs them all. It fits as a gate for a release that is not
  breaking, and as a list to read against the changelogs for one that
  is. Two cards are open for it: `just release-check` with
  `just semver-report`, and the discriminants of the enums that have
  `code()`.
- [x] Diff the public API with cargo-public-api at a breaking release **CANCELLED 2026-12-17** it found nothing the changelogs lack; reopen when a type change ships without a changelog entry
  `cargo-semver-checks` reports no changed type. `cargo public-api
  diff 0.3.0` on each crate (version 0.53.0, on nightly) lists every
  one: the `f32` fields that are `f64`, the three `ship_type` fields,
  `RateOfTurn::DegPerMin`, and the six `u8` that are `u32` in
  `marlin-klv`. Every item it lists as changed or removed is in a
  changelog; its lists of added items were not compared. It does not
  say which change breaks, does not see a discriminant, and prints the
  unchanged `next_sentence` of `OneShot` and `Streaming` as removed
  and added. It would be a second tool, on nightly, for what review
  has caught so far. [crates]
- [x] Decide whether the Other and Raw variants are non-exhaustive **DONE 2026-12-17**
  `AisMessageBody::Other { .. }` and `PrdidData::Raw { .. }` are struct
  variants of non-exhaustive enums and are not marked themselves, so
  neither can gain a field without a breaking release. ADR-0013 marks
  the structs a decoder returns and says nothing of a variant. Marking
  one later is breaking too, so decide before 0.4.0. `Other` could gain
  what every message type has, such as the MMSI; `Raw` hardly. A marked
  variant needs `..` in a pattern outside its crate: the bindings name
  every field of both, and a consumer that matches `Other { .. }` is
  unaffected. [crates]
  Landed: both are `#[non_exhaustive]` on the variant, and so is every
  other variant with named fields in a public enum:
  `StaticDataB::Reserved` and the eighteen of the seven error enums,
  which the card had not counted. `StaticDataB` is marked as an enum,
  since an edition can assign part number 2 or 3. Unit and tuple
  variants are not marked: one that needs data gets a variant beside
  it. No constructor was added, so a `SentenceSource` outside
  `marlin-nmea-envelope` cannot return `ChecksumMismatch` or
  `LineTooLong`; add one when a caller needs it. ADR-0013 holds the
  rule and ADR-0030 lost its exception for `Other` and `PrdidRaw`. No
  lint reads a variant, so a new one is checked at review.
- [x] Give AisMessageBody an mmsi accessor **CANCELLED 2026-12-17** no consumer needs it; reopen when one needs the MMSI of a message marlin does not decode
  Every AIS message type has the MMSI in bits 8 to 37, and
  `AisMessageBody::Other` holds the whole payload from bit 0. An
  `mmsi()` over every body would give the MMSI of a message marlin does
  not decode with no field on `Other`, which is the field the card on
  the `Other` and `Raw` variants expected `Other` to gain. [crates]
- [x] Make the Python message constructors keyword-only **DONE 2026-12-17**
  A message class takes its fields as positional arguments, so a field
  added among them moves every argument after it: 0.4.0 does that for
  `transmit_power`, `label` and `manufacturer_id`. Make the constructors
  keyword-only and the dataclass mirrors `kw_only=True`, so that a later
  field is additive, as `#[non_exhaustive]` makes it in Rust. Itself
  breaking: 0.4.0, or the next breaking release. Decide first which
  constructors stay positional (`ShipType(code)`, `UtcTime`,
  `Dimensions`, the `FieldState` variants). [py]
  Landed: the constructor of the binding class of a message takes
  every argument by keyword only, the required ones included
  (ADR-0030): the nine body classes, `AisMessage`, eleven classes of
  `marlin.nmea` and `St0601`, and the three factories of `Prdid`. The
  line is the one ADR-0013 draws, so `UtcTime`, `UtcDate`,
  `Dimensions`, `Eta`, `ManufacturerId`, `ShipType`, `BitReader` and
  the variant classes stay positional. `Other` and `PrdidRaw` bind an
  enum variant that is not marked in Rust and follow the other bodies.
  The mirrors of the keyword-only classes, and of `Ttm`, `Tll`,
  `Prdid`, `RawSentence` and `TagBlock`, are `kw_only`, so a
  positional class pattern on one raises. A field added later has a
  default, in the constructor and in the mirror. `test_keyword_only.py`
  makes keyword-only the default for a new class. The glossary gained
  **Value type**. `TagBlockGroupAssembler`, new in 0.4.0, takes its
  limits by keyword only as well, in a commit of its own.
- [x] Read KLV tags above 127 **DONE 2026-12-17**
  `decode` reads every tag as one byte. ST 0601 encodes a tag as
  BER-OID, where 128 and above take two bytes or more, so a set that
  carries Tag 130 as `81 02` fails with `length_overflow` or
  `item_overrun` (probed 2026-12-16). The fix widens `u8` in
  `St0601::unknown`, `TagInfo::number`, `tag_name`, `tag_number` and
  four error fields, so it is breaking: land it in 0.4.0. A consumer
  that pushes to `unknown` follows. Decide the tag type first, and read
  the encoding rule in ST 0107 and ST 0601: it has not been checked
  against either. Typed fields above 127 can follow. [klv]
  Landed: `decode` and `precision_timestamp_us` read a BER-OID tag of
  any length that fits a `u32`, and `encode` writes one in the fewest
  bytes (ADR-0029). The rule was read in ST 0601.19 7.1, ST 0107.5
  6.3.1, SMPTE ST 336:2017 Table 5 and ITU-T X.690 8.19.2. The tag is a
  `u32` in the eight places the card names. A tag with a leading `0x80`
  byte or above `u32::MAX` is the new `KlvDecodeError::BadTag`, and the
  `tag` of `ItemOverrun` is an `Option<u32>`, `None` for a tag the
  packet's end cuts off. Not landed: a typed field for any of Tags 128
  to 143, which the tag coverage card holds.
- [x] Read every def of a stub in the elided-default test **CANCELLED 2026-12-17** no stub has an async def or a def under an if; reopen when one gains either
  `stub_parameter_defaults` in `test_stub_agreement.py` reads a `def`
  that sits directly in a module or a class. It skips an `async def`
  and a `def` under an `if` (a version check), so a default written
  `= ...` there would go unchecked. A review finding on the commit that
  added the test. [py]
- [x] Write the literal defaults in the Python stubs **DONE 2026-12-17**
  The stubs write nearly every default as `= ...`; `clock`,
  `repeat_indicator` and `strict` have a literal. stubtest compares a
  literal with the default the runtime signature shows and reports one
  that differs; for `= ...` it checks the type alone. Write a literal
  wherever the runtime shows one: `None` (126 of the 182), an int, a
  bool. Keep `= ...` where the runtime shows `...` too, for an enum
  member or a Rust constant. Not breaking. [py][ready]
  Landed: 170 of the 191 defaults written `= ...` (the card's 182 was a
  miscount) are now the literal the runtime shows: 126 `None`, 30
  `False`, 14 `0`. The 21 left are 9 ints over Rust constants and 12
  enum members. stubtest reports a literal over a runtime `...` and
  does not evaluate an enum member, so neither can be written while the
  runtime shows `...`; the ints have a card. stubtest passes `= ...`
  over any default, so a test in `test_stub_agreement.py` fails on one
  that sits over a default the runtime shows.
- [x] Rename part_code of StaticDataB::Reserved to part_number **DONE 2026-12-17**
  `StaticDataB::Reserved { part_code }` names the two bits a "part
  code". ITU-R M.1371-6 Table 76 names the field the part number, and
  so do `AisError::WrongPartNumber` and the docs of the two part
  decoders. A public rename that only a direct caller of
  `decode_static_data_b` sees: `decode_message` turns the variant into
  `AisMessageBody::Other`, and Python has no such field. Decide before
  0.4.0, which is breaking already. [ais][draft]
  Landed: the rename. The field is `part_number`, with a doc alias of
  the old name and no deprecated alias. "Part code" is "part number" in
  the docs of the variant, the tests and ADR-0002; the 0.2.0 changelog
  entry keeps the name that release shipped. The glossary gains **Part
  number**, with "part code" under _Avoid_.
- [x] Check the message type an AIS body decoder takes **DONE 2026-12-17**
  The nine public body decoders of `marlin-ais`
  (`decode_position_report_a` to `decode_static_data_b_24b`) take the
  bits of a payload, skip its message type and never compare it, nor
  the part number of a Type 24: the payload of another message type is
  read by the wrong layout. The sentence decoders of `marlin-nmea-0183`
  check their sentence type from 0.4.0. Decide whether these follow: an
  `AisError` variant, Types 1, 2 and 3 under one decoder, the two parts
  of Type 24. Breaking for a Rust caller of a body decoder alone;
  `decode_message` is unchanged and Python has none of them. Decide
  before 0.4.0. [ais][draft]
  Landed: the check. Each of the nine body decoders returns the new
  `AisError::WrongMessageType { got }` for a payload of another message
  type; `decode_position_report_a` takes Types 1, 2 and 3. The two part
  decoders of Type 24 return `AisError::WrongPartNumber { got }` for
  another part number, and `decode_static_data_b` takes every part
  number. The message type is reported before the part number and the
  length, and a payload too short to hold the field compared is
  `PayloadTooShort`. Neither variant names what the decoder takes:
  `AisError` stays within 16 bytes. `decode_message` never returns
  either; a unit test and the `ais_parser` fuzz target hold that. The
  glossary gains **Message type** and **Body decoder**.
- [x] Share one constant per sentence type between decode and its decoder **CANCELLED 2026-12-17** tests hold the two strings together; reopen when a mismatch passes the tests or a third place needs the string
  `marlin-nmea-0183` writes each sentence type twice: in the arm of
  `decode_with` that picks a sentence decoder, and in the decoder,
  which compares the sentence type of its sentence with it. A mismatch
  cannot pass: `decode` would return `WrongSentenceType` for every
  sentence of that type, which fails each dispatch test of the type
  and the fuzz target. One constant for both would need a re-export
  for each of the ten modules and const patterns in the `match`, to
  make structural what the tests already hold. Found by the review of
  the sentence type check.
- [x] Let Python decode a vendor sentence with a standard layout **CANCELLED 2026-12-17** no consumer has one; reopen when a consumer has such a sentence to decode from Python
  A sentence decoder of `marlin.nmea` takes a sentence of its own
  sentence type and no other. A device that sends a standard layout
  under another address, a proprietary one for instance, cannot be
  given to `decode_gga` or a sibling: a `RawSentence` is read-only in
  Python and has no constructor. In Rust the caller sets
  `sentence_type` on a clone of the sentence. Python would need a
  constructor for `RawSentence`, or a copy of one under another
  sentence type. Decided with the sentence type check: no consumer is
  known to have such a sentence.
- [x] Say or check the sentence type a typed NMEA decoder takes **DONE 2026-12-17**
  `marlin.nmea.decode_gga` and its nine siblings do not read the
  sentence type: `decode_hdt` on a GGA sentence returns
  `Hdt(heading_true_deg=123519.0)`. The Rust doc puts the check on the
  caller; no Python doc says so, and the `decode_*` functions have no
  docstring in the stub. Decide: say it on the Python side (docstrings
  and the guide), or have the binding raise for another type, which is
  breaking and parts from Rust. The docs may be all it needs: `decode`
  dispatches on the type, and a caller of `decode_gga` has usually
  read it. [py][draft]
  Landed: the check, in Rust. Each sentence decoder of
  `marlin-nmea-0183` returns `Nmea0183DecodeError::WrongSentenceType`
  for a sentence of another sentence type, compared as `decode` matches
  it and reported before a field count. `marlin.nmea` raises
  `Nmea0183DecodeError` for it, and the class gains a `variant`. The
  rustdoc of the twelve decoders says one thing, and each `decode`
  function of `marlin.nmea` has a docstring at runtime and in the
  stub. Not landed, on purpose: no unchecked sibling, and nothing for a
  vendor sentence from Python, which has a cancelled card. The AIS body
  decoders have a card of their own.
- [x] Declare the body classes, type tags and conversions from one table **CANCELLED 2026-12-16** tests hold the three tables together; reopen when a fourth table appears or a mismatch passes the tests
  The Python bindings write the relation of an AIS message type, its
  body class and its type tag three times in `src/ais.rs`:
  `message_body_to_py` gives the class of a decoded body, `tag_for` its
  type tag, and `body_classes!` the type tags the constructor takes for
  a class. The third follows from the first two. The tests hold them
  together in both directions: one decodes a message of each type tag
  and holds its class, and the constructor tests take and refuse pairs
  by the same table. One macro for all three would have to carry arms
  of different shapes (`from` and `try_from`, the fields of `Other`,
  three variants over one class) and would read worse than the three
  short tables. Found by the review of the constructor checks.
- [x] Hold the numbers a Python constructor takes to their wire ranges **CANCELLED 2026-12-16** a range is held where a value is encoded (ADR-0028); reopen on a consumer's bug traced to a number built out of range
  No constructor of the bindings checks a number against the range of
  its wire field: `AisMessage` takes a repeat indicator of 200,
  `PositionReportA` an MMSI above 30 bits, `Eta` a month of 99, `Other`
  a message type above 63 and `UtcTime` an hour of 99. A setter of
  `St0601` takes a latitude of 999, and `marlin.klv.encode` raises for
  it. A number out of range is read back as it was given, and nothing
  is known to go wrong for it. Decided with the constructor checks of
  `AisMessage`: a check on one field would be an exception with no
  rule, and a check on every number is work no consumer has asked for.
- [x] Decide what the AisMessage constructor checks beyond type_tag **DONE 2026-12-16**
  `marlin.ais.AisMessage` takes a `type_tag` that disagrees with the
  class of its body (`"type1"` over a `StaticDataB24A`), a body that is
  no body class, and a `repeat_indicator` above 3. Only `type_tag` is
  held to its set. For every body class but `PositionReportA` the class
  fixes the type tag, so the constructor could check the pair or derive
  the tag. `to_dataclass` raises `TypeError` for a body that is no body
  class; a check in the constructor would move that. Each check is
  breaking for a hand-built message. [py][draft]
  Landed: the body and the pair. The constructor raises `TypeError`
  for a `body` that is no instance of a body class, and `ValueError`
  for a type tag that the class of the body does not take: a
  `PositionReportA` takes three type tags and every other body class
  one. The type tag is checked, never derived, so the signature is as
  it was. `to_dataclass` loses its check for the body, which no message
  reaches. Not landed, on purpose: the repeat indicator is not held to
  0 to 3, and nothing a body holds is checked, `Other(msg_type=1)`
  under `"other"` included. ADR-0028 draws the line: a constructor
  checks the kind of an argument, not the range of its wire field. The
  stub has no overloads for the pair, which is a runtime check. The
  glossary gains "message body" and "body class". The changelog has a
  breaking entry and the migration guide a passage.
- [x] Default AisParser clock to "auto" and reject None **DONE 2026-12-16**
  `AisParser.one_shot` and `streaming` take `clock: ClockMode | None`,
  and `None` means `"auto"`: two spellings of one clock mode. Beside
  `timeout_ms` and `group_timeout_ms`, where `None` means off, it reads
  as "no clock", yet with an age limit set the parser reads
  `time.monotonic_ns`. Make the signature `clock: ClockMode = "auto"`,
  in the bindings and the stub, and raise `TypeError` for `None`.
  Breaking for a caller that passes `None`. [py][draft]
  Landed: `AisParser.one_shot` and `streaming` take
  `clock: ClockMode = "auto"`, in the bindings and the stub. `None`
  raises the `TypeError` pyo3 raises for a value that is no `str`, as
  `checksum=None` does, with no message of the bindings' own and no
  release that only warns. `clock` is keyword-only too, which this card
  did not ask for: the same argument in the same breaking release, so a
  caller changes its call sites once. `timeout_ms` stays the one
  positional argument. Three tests hold both constructors: `None`
  raises, a parser built with an age limit and no `clock` reads
  `time.monotonic_ns`, and a positional `clock` raises. The stub writes
  the default as a literal, so stubtest holds it to the runtime
  signature. The changelog has a breaking entry and the migration
  guide a passage.
- [x] Decide whether marlin.nmea.DecodeError takes its crate prefix **DONE 2026-12-16**
  `Nmea0183DecodeError` is the one Rust error enum that Python raises
  under another name, `marlin.nmea.DecodeError`: `AisError`,
  `EnvelopeError` and `KlvDecodeError` keep theirs. ADR-0010 keeps the
  short name because `marlin.nmea` scopes it. A rename is breaking, and
  0.4.0 already breaks. Decide before 0.4.0 ships: rename it, and
  whether the old name stays as an alias; or keep it and say why in
  ADR-0010. A rename changes a public name, so it needs a changelog
  entry and a line in the migration guide. [py][draft]
  Landed: it does. `marlin.nmea.Nmea0183DecodeError` replaces
  `DecodeError`, with no alias, as the other renames of 0.4.0 have
  none. What raises it and its message are unchanged. ADR-0010 loses
  its exception and states the rule: an exception class that binds a
  Rust error enum takes the enum's name, and a class with no enum
  behind it (`MarlinError`, `KlvError`, `ReassemblyError`,
  `GroupDiscardedError`) has a name of its own. The reason ADR-0010
  gave did not hold: a module scopes a name at the import only, and a
  `repr()` or a log prints the class name alone. A test in
  `test_iterator_names.py` holds `__name__` to the exported name for
  every error class. It is the one check that fails for a class
  created under one name and registered under another, and for an
  alias kept in both the runtime module and the stub. The changelog
  has a breaking entry and the migration guide a passage; both say
  that an `except` clause naming the old name raises `AttributeError`
  only when an exception reaches it.
  Carded from it: "Give each Python exception its public module as
  __module__".
- [x] Type AisMessage.type_tag as a Literal in the stub and dataclass mirror **DONE 2026-12-16**
  `marlin.ais.AisMessage.type_tag` holds one of eleven strings (`"type1"`
  to `"type24b"`, and `"other"`) and is typed `str`, in the stub and in
  the `AisMessage` of `marlin.dataclasses`. The constructor takes any
  `str` unchecked, so a hand-built message can hold a string outside the
  set. Decide whether the constructor raises for one, then type the
  property, the argument and the dataclass mirror's field with one
  alias, as `PrdidVariant` is, and hold it to the bindings with a test.
  It changes a public type, so it needs a changelog entry. [py][draft]
  Landed: the constructor raises `ValueError` for a string outside the
  eleven, and the message lists them. One alias, `marlin.ais.TypeTag`,
  types the stub's argument and property and the dataclass mirror's
  field. In the bindings the type tag is an enum declared from one
  list, which the parser path and the constructor share, so the
  message names every type tag a parser can return. `test_ais.py`
  builds the text it expects from the alias, which holds the alias to
  the bindings in both directions, and builds a message for each member
  from a table that pairs it with a body of its own class.
  `test_dataclasses.py` holds the annotation of the dataclass mirror.
  A further test decodes a message of each type tag and holds the type
  tag and the class of the body: six of the eleven had no such test.
  The changelog has an Added entry for the alias and a breaking entry
  for the raise and the three types; the migration guide has a
  paragraph. "Type tag" is a glossary term.
  Carded from it: "Decide what the AisMessage constructor checks beyond
  type_tag".
- [x] Hold ClockMode to the strings AisParser accepts **DONE 2026-12-16**
  `marlin.ais.ClockMode` is the `Literal` of `"auto"` and `"manual"`,
  and the stub agreement test holds the stub to the runtime alias.
  Nothing holds the alias to the bindings: no test reads it, and none
  checks that `clock` with another string raises `ValueError`. Add a
  test that `AisParser.streaming` takes each member of the alias and
  raises for a string outside it. [py][ready]
  Landed: two tests in `test_ais.py`, over `one_shot` and `streaming`
  alike. Each member of the alias builds a parser; `"system"`, `"Auto"`
  and `""` raise `ValueError`, with the whole message matched. The set
  is not compared as `Kind`'s is: accepted strings cannot be listed
  from Python, so a string the bindings gain is not caught. The tests
  say nothing about `clock=None`. The `AisParser` docstring says that
  another string raises, and no longer says that the clock is never
  advanced with no age limit set; the changelog has a Fixed entry for
  both. "Clock mode" is a glossary term with two members: the docstring
  and a comment no longer count three, and the README heading is "AIS
  timeouts and clock modes".
  Carded from it: "Default AisParser clock to "auto" and reject None".
- [x] Type Prdid.variant as a Literal in the Python stub and mirror **DONE 2026-12-16**
  `marlin.nmea.Prdid.variant` holds one of three strings (`"raw"`,
  `"pitch_roll_heading"`, `"roll_pitch_heading"`) and is typed `str`,
  in the stub and in the `Prdid` of `marlin.dataclasses`. A type checker
  holds nothing about it, where it holds the `variant` of every error
  class. Decide whether the two share one alias, as `Kind` is shared,
  and what holds the strings to the binding: the test of the error
  classes reads annotated attributes and this one is a property. It
  changes a public type, so it needs a changelog entry. [py][draft]
  Landed: the two share one alias, `marlin.nmea.PrdidVariant`, exported
  as `Kind` is; `marlin.dataclasses` imports it. `Prdid` keeps its
  shape, and the alias does not narrow `body`: a `match` on the class
  of `body` does. `test_nmea.py` holds the alias to the `variant` of the
  three static constructors, and its set is annotated with the alias so
  that mypy and pyright hold the stub property. `test_dataclasses.py`
  holds the annotation of the dataclass mirror. The changelog has an
  Added entry for the alias and a Changed entry for the two types, not
  marked breaking: no call changes at runtime. Carded from it: "Type
  AisMessage.type_tag as a Literal in the stub and dataclass mirror"
  and "Hold ClockMode to the strings AisParser accepts".
- [x] Raise KLV decode failures as a KlvDecodeError class **DONE 2026-12-16**
  `marlin.klv.decode` and `precision_timestamp_us` raise `KlvError`, the
  base class of `KlvEncodeError` and `KlvSplitError`. So the stub types
  `KlvError.variant` as the strings of all three, and a `match` over a
  caught decode failure is exhaustive only with arms for strings that
  `decode` never raises. A `KlvDecodeError(KlvError)` would carry the
  strings of `decode` alone and take the Rust enum's name; `except
  KlvError` would still catch all three. ADR-0010 keeps the name
  `KlvError` for a decode failure and weighs no typing, so its sentence
  changes with this. [py][draft]
  Landed as carded: `decode` and `precision_timestamp_us` raise
  `KlvDecodeError`, whose `variant` is a `Literal` of the strings of a
  decode. `KlvError` is the base class and is never raised bare. It
  keeps the strings of every subclass in the stub, so a handler that
  catches the base and reads `variant` still type-checks; without it
  on the base, mypy and pyright both report that read. The class
  carries `variant` only: the offset, the tag and the checksums stay in
  the message. The changelog entry is under Changed and names what does
  change, `type(e) is KlvError` and the name in a `repr()`; the
  Unreleased entries name `KlvDecodeError` for what 0.4.0 raises.
  `test_error_variants.py` names the class in the rows of `decode` and
  fails on a row for `KlvError`. ADR-0010 now says what is left; the
  card "Decide whether marlin.nmea.DecodeError takes its crate prefix"
  holds that.
- [x] Decide how an f32 field reads in Python **DONE 2026-12-16**
  A Rust `f32` field reaches Python widened to a double, so a decoded
  12.3 kn reads `12.300000190734863`: `== 12.3` is false, and every
  repr and JSON dump carries the digits. Measured 2026-12-15 on
  `speed_over_ground_kn`. Either convert through the shortest decimal
  that names the `f32`, which gives `12.3`, or leave it as numpy does
  for a `float32`. May not need doing: the value is exact for the `f32`
  the decoder holds, and a caller who compares floats uses a tolerance.
  [py][draft]
  Decided in the Rust crates, not in the bindings: a decoded
  floating-point number is an `f64` (ADR-0027). The 30 `f32` fields of
  `marlin-nmea-0183`, the 8 of `marlin-ais` and `RateOfTurn::DegPerMin`
  changed type, and the decoders compute in `f64`, so a field sent as a
  decimal holds the `f64` nearest it and Python reads `12.3`. The fix
  moved because the widening was not Python's alone: a Rust consumer
  rounded every field back after it. The conversion through the
  shortest decimal was tried over all 2^32 floats and is sound, but
  costs a read and leaves the narrowing in the decoder. A computed
  number is not rounded: the rate of turn, a PSXN angle from radians or
  a sine. One state changed: a PSXN pitch sine within 3e-8 of ±1 gave
  90° and an invalid roll, and now gives the angle and a roll. The
  Python constructors keep the double they are given. A clippy lint on
  `f32` holds the rule where the type is named. Not measured: the cost
  of `f64` on a target with no double-precision FPU.
- [x] Give the Python message classes equality **DONE 2026-12-16**
  A message class is frozen and has no `==`, so two decoded messages
  that hold the same values compare unequal, by identity:
  `Gga(b"GP") == Gga(b"GP")` is `False`. A caller compares the dataclass
  mirrors instead. `Unknown`, `Dimensions`, `Eta`, `UtcTime` and the
  envelope classes do compare by value. Decide first whether a message
  is hashable too: its fields hold floats, and some hold a nested
  class. [py][draft]
  Landed as one rule for every binding class that holds data
  (ADR-0026): it compares by what it holds, and hashes by value when it
  is frozen. That took in 27 classes, more than the card named: the
  message classes with `AisMessage` and `TaggedAisMessage`, and also
  `PsxnLayout`, `DecodeOptions` and `St0601`. A message is hashable:
  Python hashes a float, and `0.0` and `-0.0` hash alike. `St0601` has
  setters and so has no hash, which makes `hash()` of one raise
  `TypeError`. A binding object is never equal to its dataclass mirror.
  The parsers, `BitReader` and `TagBlockGroupAssembler` keep identity,
  and a test over every public class holds the rule. The Rust
  `DecodeOptions` gained `PartialEq`, `Eq` and `Hash` for it, and
  `PsxnLayout`, `PsxnSlot` and `PrdidDialect` gained `Hash`. Not done:
  no constructor rejects a NaN. An object built by hand around one is
  unequal to itself and is not found again in a `set`; no decoder
  yields one.
- [x] Split the Type 24 Part B vendor ID into its three parts **DONE 2026-12-15**
  `StaticDataB24B::vendor_id` reads all 42 bits as seven 6-bit
  characters. ITU-R M.1371 defines the first 18 bits as three
  characters, the manufacturer's ID, then a 4-bit unit model code and
  a 20-bit unit serial number, so the last four characters of the
  string are not text. The doc comment says so and leaves the split to
  the caller. Decide the shape, what the all-zero field reads as, and
  whether `vendor_id` stays beside the parts. Breaking, and the Python
  bindings mirror it. [ais][draft]
  Landed as a second reading beside the first (ADR-0025).
  `StaticDataB24B::manufacturer_id` is a `ManufacturerId` with
  `mnemonic_code`, `unit_model_code` and `unit_serial_number`, each a
  field state. `vendor_id` stays, unchanged: the premise above was half
  right. Editions 2 and 3 define the field as seven characters of text
  and edition 4 split it, stations of both kinds are on the air, and a
  Type 24 does not say which it comes from, so the last four characters
  are text from one station and two numbers from the next. Both
  readings are decoded every time and the crate does not judge between
  them. The three open points: the shape is a closed struct of three
  wire fields; an all-zero field reads as every member not available,
  and so do unit model code 0 and unit serial number 0 alone; and
  `vendor_id` stays. Not breaking in Rust. In Python `manufacturer_id`
  stands after `vendor_id`, which moves the positional arguments after
  it. The tests read five sentences recorded off the air.
- [x] Bound the unfinished attempt, not the streaming buffer **DONE 2026-12-15**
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
  Landed as a maximum line length (ADR-0024):
  `Streaming::new().with_max_line_len(n)`, 4096 bytes unless set. `feed`
  keeps every byte. An attempt that has not ended within the maximum
  yields one `LineTooLong`, whether it stands whole in the buffer or
  not, and scanning resumes at the first byte past the maximum, so the
  yield no longer depends on the split. `Streaming::with_capacity`,
  `Parser::streaming_with_capacity`, `DEFAULT_MAX_BUFFER_SIZE` and
  `BufferOverflow` are removed, and the Python parsers take a
  keyword-only `max_line_len`. The three open points: nothing bounds a
  caller that never pulls, which holds all it has fed; the error is
  `LineTooLong`; it carries the maximum and no count, since the length
  of the line is not known when it is raised. Not done: a second bound
  on the buffer, and a maximum for `OneShot` or `parse`, where the
  caller delimits the frame. The capture that showed the loss, 837 of
  9,047 sentences when fed whole, yields all of them.
- [x] Reset the streaming buffer when every byte is consumed **DONE 2026-12-15**
  `Streaming::feed` compacts once the cursor passes half the maximum, or
  when a feed needs the room. A caller that pulls after every feed
  leaves little unconsumed, yet the buffer grows to about half the
  maximum before the first compaction: some 32 KiB walked where the
  4 KiB first allocation would do. Clearing the buffer at the start of a
  feed when the cursor stands at its end costs no copy. The gain is a
  guess, since the crate has no benchmark: measure first.
  [envelope][draft]
  Landed with the maximum line length (ADR-0024), which took away the
  maximum the trigger measured against. `feed` releases the consumed
  bytes when they are more than half of the buffer, and a buffer that
  is consumed whole is cleared with no copy. Measured on a capture of
  709,858 bytes with a pull after every feed. In 128-byte reads the
  buffer peaks at 326 bytes in a 4 KiB allocation, where it peaked at
  33 KiB in 64 KiB; 172,974 bytes are moved where 669 were. In 4 KiB
  reads it peaks at 4,196 bytes in 8 KiB, with 6,261 bytes moved where
  498 were. The crate still has no benchmark.
- [x] Queue BufferOverflow only when unconsumed bytes are dropped **DONE 2026-12-15**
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
  Landed as carded: a feed that needs the room releases the consumed
  bytes first, wherever the cursor stands, and takes the overflow path
  only if the unconsumed and the new bytes still pass the maximum. A
  byte is consumed once a pull has stepped past it, so bytes fed and
  never pulled still overflow. The band was wider than half the
  maximum: feeds of 100 bytes at a maximum of 256 showed it too. Four
  tests hold the rule, one of them a sweep over sentence lengths and
  feed sizes with a pull after every feed. The error's doc no longer
  calls it a signal about the feed in every case; the rule is stated
  once, in the `Streaming` docs, and `GLOSSARY.md` has **Buffer
  overflow** and **Unconsumed bytes**. No 0.3.x release carries it. A
  feed larger than the maximum still loses its own front; the card
  "Bound the unfinished attempt, not the streaming buffer" holds that.
- [x] Type KlvError.variant as a Literal in the Python stub **DONE 2026-12-15**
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
  Landed as carded: the base is a `Literal` of the twelve, and the two
  subclasses keep their narrowing and its pyright ignore, because the
  runtime attribute is plain and writable and a stub property would be
  absent at runtime. The `Literal` is inline in the public stub, with no
  exported alias. `KlvEncodeError.kind` had the same looseness and is
  `marlin.field.Kind | None`. Nothing held a `variant` `Literal` to the
  strings the bindings set, so `test_error_variants.py` raises every
  string of the five error classes that have one (the three of
  `marlin.klv`, `EnvelopeError`, `EnvelopeGroupError`) and holds each
  `Literal` to its rows; `decode` had no test for `"truncated"` or
  `"length_overflow"`. The changelog entry is under Changed. A decode
  failure is still typed as all twelve; the card "Raise KLV decode
  failures as a KlvDecodeError class" holds that.
- [x] Type the binding iterators as Iterator and name them for what they yield **DONE 2026-12-15**
  The public stubs declare `_AisIterator`, `_NmeaIterator` and
  `_EnvelopeIterator` as what `__iter__` returns. At runtime the classes are
  `PyAisIterator`, `PyNmeaIterator` and `PyEnvelopeIterator`: the `#[pyclass]`
  attributes set no Python name. The stub names are absent at runtime, so
  nothing checks them. Fix: `#[pyclass(name = ...)]` on the three, stubs
  matched to it. [py][ready]
  Carded as "Give the parser iterator classes one name in stubs and
  runtime". Landed another way, and for six classes: the iterators of
  `lines()`, `tagged()` and `marlin.klv.packets()`, new in 0.4.0, had
  the same two names. Each of the six offers only `__iter__` and
  `__next__`, so the stubs return a `collections.abc.Iterator` of what
  is yielded and declare no class for it, as typeshed does for such an
  iterator; one name in both would have kept a class that nothing but
  the name test reads. The runtime classes take a Python name, that of
  what they yield (`RawSentenceIterator`, `LineIterator`,
  `Nmea0183MessageIterator`, `AisMessageIterator`,
  `TaggedAisMessageIterator`, `PacketIterator`), and stay unexported. A
  test holds every top-level class of a public stub to the runtime
  module, which stubtest does not do for a private name, and another
  that no class of the extension carries the name of its Rust struct.
  The changelog entry is under Fixed. No ADR and no glossary entry.
- [x] Name each value in a Python repr by its property **DONE 2026-12-15**
  A binding class's `__repr__` named its values with names that match
  neither the properties nor each other: `lat`, `lon` and `sog` in the
  AIS position reports, `sog_kn` and `cog_true` in `Rmc`, `course_true`
  in `Vtg`, `heading_magnetic` in `Hdg`, `roll` and `pitch` in `Psxn`,
  while `Hdt` printed `heading_true_deg`. Name each value by its
  property, as ADR-0014 names them. Changes text a caller may log or
  compare, so it is a Changed entry. [py][draft]
  Landed, wider than asked: twelve message classes printed 29 such
  names, and each repr showed a few properties chosen by hand. A class
  that has properties now prints every one of them under the property's
  name, in the order of its dataclass mirror, each value as Python
  prints it: the AIS and 0183 message classes with `Other`,
  `AisMessage`, `Unknown`, `Psxn`, `Prdid` and its three body classes,
  which had no repr, `St0601`, and `UtcTime` and `UtcDate`, which print
  keywords. One helper builds them, and an agreement test holds every
  class with properties to the rule or names it as printing another
  form. The classes that hold bytes or lines as sent keep a summary:
  a `RawSentence` says `14 fields`, a `Packet` prints its key in hex
  with no `key=` before it, and their values print as Python prints
  them. A `PsxnLayout` prints its string in Python's quotes, alone and
  in a `DecodeOptions`; `BitReader` is unchanged. The guide says
  the text of a repr may change in any release, so the entry is under
  Changed. No ADR and no glossary entry. Found and carded: `f32` fields
  widened to a double, and message classes with no equality. The card
  was titled "Make the Python repr labels match the field names".
- [x] Name the sentence source in the glossary and the docs **DONE 2026-12-15**
  The glossary called a `OneShot` or a `Streaming` a source in one
  entry and a parser in three, and had no entry for the thing itself.
  Landed: a **Sentence source** entry, a role name for what is fed
  bytes and yields sentences or lines, with "source" for short, and a
  **Typed parser** entry for what wraps one; the frame, source mode,
  streaming and checksum policy entries say so, and the talker entry
  no longer says "source" for a device. The Rust doc comments say
  "source" where they speak of a `OneShot`, a `Streaming` or what a
  typed parser wraps, and the docstrings of the three Python classes
  that said "envelope parser" of one source follow. "Parser" stays a
  general word: `Parser`, `OneShotParser` and `StreamingParser` keep
  their names, and variable names, the crate headlines and the rest
  of the Python docs were not touched. [docs]
- [x] Add a checksum policy to the envelope sources **DONE 2026-12-14**
  A source required `*hh` on every sentence, and a device that sends
  none could not be read. Landed for 0.4.0 (ADR-0023):
  `ChecksumPolicy { Required, Optional }`, `Required` by default, set
  with `with_checksum_policy` on `OneShot`, `Streaming` and `Parser`.
  `Optional` yields a sentence with no checksum, `checksum_ok = false`,
  which ends at a line end, or in one-shot at the end of the frame. A
  mismatch and malformed digits stay errors, and `*00` is a checksum
  like any other. `parse`, `parse_line`, the typed crates and KLV take
  no policy. The Python parsers take `checksum=`, with
  `marlin.envelope.ChecksumPolicy`. A TAG block group gives back a
  sentence that has no checksum. The `envelope` fuzz target runs both
  values. The TAG block checksum stays advisory (ADR-0006).
  Not landed, and not planned: a value that accepts a checksum that
  mismatches, which a capture of a device that sends a wrong or a
  constant checksum would reopen; a policy argument on `parse`; a
  getter for the policy. No TCMS capture was at hand: the design rests
  on what other parsers and devices are known to do. [envelope]
- [x] Decide whether a second `s:` in one TAG block is rejected **CANCELLED 2026-12-14** it stays read, the last one winning; reopen when a consumer needs NMEA 0183 4.10 (7.9.6) held
  NMEA 0183 4.10 (7.9.6) allows one `s:` in a TAG block, and the
  envelope reads a second one: `TagBlock::source` gives the last, by
  the rule of IEC 61162-450 (edition 1.1, 7.2.3.1) for a code given
  more than once. The question was a clause of the card "Add a checksum
  policy to the envelope sources", then titled "... the envelope
  Parser", which asked whether the default policy should reject it.
  Decided 2026-12-14, when that policy was designed: it is a rule on
  the fields of a TAG block, with no checksum in it, so the policy does
  not cover it and nothing rejects it. [envelope]
- [x] Decide whether reassembly keys on the TAG block source **CANCELLED 2026-12-14** the key stays; reopen on a `Replaced` record, or a message whose fragments disagree on `s:`, from a feed that merges receivers
  `AisReassembler` keys a partial on `(channel, sequential_id)`. Each
  receiver assigns its own sequential ids, so a feed that interleaves the
  fragments of two receivers can put two messages on one key: the second
  first fragment replaces the first partial, and a continuation of the
  first message is then appended to the second. Options: add the source
  to the key, or leave splitting by source to the caller, which the docs
  ask for today. Since 0.4.0 a fragment's TAG block run reaches the
  reassembler on `AivdmHeader::tag_blocks`; the tagged pull gives the run
  of a group to the first fragment of a message alone, so a key needs it
  on each. Affects nexus: many receivers, one reassembler. [ais][draft]
  Decided 2026-12-14: the key stays `(channel, sequential_id)`, with
  no source in it and no check of the source on a continuation.
  Measured that day on a capture of the Kystverket feed, which merges
  receivers: 9,047 sentences, 71 values of `s:`, 1,503 messages of two
  fragments. Every second fragment directly follows its first; the two
  carry the same `s:` and the same `c:` in 1,451 pairs, and the other
  52 pairs have no TAG block; and a key with `s:` in it completes the
  same 1,503 messages. Nine other decoders were read. Two put the
  station in the key: libais for the old USCG format, and ais-tools of
  Global Fishing Watch only for a line with no `g:`, after a key with
  the station failed on real data whose second line carried `g:`
  alone. No report was found of a decoder that joined the fragments of
  two receivers. IEC 61162-1:2007 (7.3.8) has a listener check that
  the sentences of a message are contiguous, and the tagged pull feeds
  the fragments of a TAG block group back to back. A key with `s:`
  would need the first `s:` of a run, since the last is a relay's; a
  rule for a continuation that has none; and a `DiscardedPartial` that
  names it, which is `Copy` and sits in an `AisError` held to 16
  bytes. The docs of `AisReassembler` and `docs/architecture.md` now
  say why `s:` is not in the key, and the glossary has **Sender**.
  Reopen on either, from a real feed that merges receivers: a
  `Replaced` discard record, or a tagged message whose fragments carry
  different `s:` fields. Neither shows a first fragment that was lost
  and its continuation joined to another receiver's partial on the
  same key: that leaves no record.
- [x] Decide how unix_time reads a c: with a decimal fraction **CANCELLED 2026-12-14** already decided; reopen when a consumer wants the fraction from `unix_time` itself
  `TagBlock::unix_time`, and the same reader on `TagBlocks` and
  `TagBlockGroup`, take one or more ASCII digits, so `c:1767225590.123`
  reads as `None`. nexus reads such a fraction with a reader of its
  own, for feeds that libais is said to document; no such feed was
  checked here. Decide whether the readers take a fraction and what
  they return then: the unit is already the sender's, seconds or
  milliseconds. It changes what a reader returns, so it wants a
  changelog entry and the Python mirror. [envelope][draft]
  Not a decision left open: the changelog of `marlin-nmea-envelope` for
  0.4.0 records that `unix_time()` is `None` unless the value is whole
  digits, and that a `c:` with a decimal fraction is read through
  `fields()`. The card was written on 2026-12-14 before that entry was
  read. A caller that wants the fraction, as nexus does, reads the
  field itself.
- [x] Carry TAG blocks through the AIS typed parser **DONE 2026-12-14**
  `AisFragmentParser::next_message` yields an `AisMessage` and no TAG
  block, from a grouped feed or any other, so a caller that wants `s:`
  or `c:` drives a source, the assembler and `AisReassembler` itself.
  Decided 2026-12-14: a second pull, `next_tagged_message`, yields a
  `TaggedAisMessage`, the message with the TAG blocks of the lines that
  carried it, those of the whole TAG block group when a line is in one.
  It pulls lines through a new `LineSource` trait and uses complete
  groups only; `next_message` is unchanged. Python mirrors it. Additive,
  for 0.4.0. [ais][ready]
  Landed for 0.4.0 (ADR-0022), as decided. `LineSource` is a trait of
  the envelope beside `SentenceSource`. The TAG block run of a fragment
  rides on `AivdmHeader::tag_blocks` and waits in the reassembler with
  its partial, so `ReassembledPayload::tag_blocks()` gives it to a
  caller that drives the reassembler by hand too. The tagged pull feeds
  a `TagBlockGroupAssembler` of its own (`with_group_assembler`,
  `group_assembler()`, one `tick` for both clocks). A line its group
  cannot use is not decoded: `AisError::Group` for the line,
  `AisError::GroupDiscarded` with the discard record for a group. That
  record is boxed, and `AisError` is 16 bytes where a test held it to
  8. Python has `AisParser.next_tagged_message()`, `tagged()`,
  `TaggedAisMessage`, `GroupDiscardedError` and three keyword-only
  arguments for the groups. A fuzz target, `ais_tagged_parser`, holds
  the limits and the runs. Not done: `Nmea0183Parser` has no such pull
  (its card is closed below; the crate docs show the loop), and the
  reassembly key is as it was (its card is open).
- [x] Carry TAG blocks through Nmea0183Parser **CANCELLED 2026-12-14** no consumer reads a TAG block there; reopen when one asks
  `Nmea0183Parser::next_message` yields a `Nmea0183Message` and no TAG
  block. Decided with the card of the AIS typed parser on 2026-12-14
  and not done: a sentence needs no reassembly, so a caller pulls lines
  from a source, feeds a `TagBlockGroupAssembler` and calls
  `decode_with` with the sentence's `tag_blocks` in hand, in about ten
  lines. The crate docs gain that loop as an example when the AIS pull
  lands. [nmea-0183]
- [x] Move marlin-ais from ITU-R M.1371-5 to edition 6 **DONE 2026-12-14**
  The crate decodes and cites edition 5; edition 6 (02/2026) replaces
  it. Known differences in fields the crate decodes: EPFD 9 is BDS and
  12 to 14 are assigned (the invalid state today); the table and annex
  numbers of every citation have moved. The ship type and the AIS
  version indicator moved on their own. First step: read each decoded
  message (Types 1 to 3, 5, 9, 18, 19, 21, 24) against edition 6 and
  list what differs. A code that turns from invalid to a value changes
  behaviour, so this wants a breaking minor: 0.4.0 if ready before
  release prep, else the next. [marlin-ais][draft]
  Landed for 0.4.0 (ADR-0021): every station is read against edition
  6, with no mode per edition. The reading found more than the card
  knew. Edition 6 takes spare bits for two fields, now decoded:
  `transmit_power` on Types 1 to 3 and 18, and `vdes_capabilities` on
  Type 24 Part B. A Type 21 name extension that starts with `@@@` is a
  label, now `AidToNavigationReport::label`, and the `@` padding of a
  short name no longer stands between the name and its extension.
  EPFD 9 and 12 to 14 are values (`Bds`, `IntegratedPnt`,
  `InertialNavigation`, `TerrestrialRadioNavigation`). Five names
  follow a meaning that moved: `EpfdType::CombinedGnss` and `Loran`,
  `NavStatus::Underway`, `AtonType::RaconOrMaton` and
  `FixedStructure`. Navigational status 11 and 12 are values
  (`TowingAstern`, `PushingAheadOrTowingAlongside`): both editions
  assign them, and the crate had read them as reserved. The citations
  name edition 6, and the Python bindings mirror all of it.
  Kept: `EpfdType::Surveyed`, `NavStatus::UnderwaySailing`,
  `SarAircraftPositionReport` (edition 6 renames Type 9 in its heading
  and not in its tables) and `vendor_id`. IMO number 0 and the all-`@`
  vendor ID stay not available, though edition 6 no longer states
  either.
  Not done: no sentence recorded off the air carries the new bits or
  codes, so the tests build their payloads; four are pinned as armored
  strings for the Python tests. Type 28, which edition 6 adds, has its
  own card. M.2092, which defines what the VDES capabilities name, was
  not read: the variants take edition 6's row texts.
- [x] Settle American or British spelling in identifiers **DONE 2026-12-14**
  marlin-ais had `draught_m` next to `NavStatus::ConstrainedByDraft`.
  `DistanceUnits::Kilometers`, `special_maneuver` and `ManeuverIndicator`
  were American while their docs said "kilometres" and "manoeuvre".
  Landed for 0.4.0 (ADR-0020), and not as one spelling: the standards
  do not share a dialect, so a name and the prose around it take the
  spelling of their own. marlin-ais is British, as ITU-R M.1371 is:
  `ManoeuvreIndicator`, `special_manoeuvre`,
  `NavStatus::RestrictedManoeuvrability` and
  `NavStatus::ConstrainedByDraught`, in Rust and in Python, with no
  alias for an old name and a search alias on each. marlin-nmea-0183,
  marlin-nmea-envelope and marlin-klv are American, so `Kilometers` and
  `frame_center_*` stay; "armor" stays as a glossary term. Everything
  else is British with "-ise". The prose was swept, and
  `just spell-check` runs typos once for each dialect in `just ci` and
  in CI.
  Not done: British typos does not flag "meters" in a British file,
  which stays a review matter. The text of edition 6 was not read; the
  rule gives status 3 the same name whichever way it spells the word.
- [x] Give OneShot and Streaming an inherent feed and next_sentence **DONE 2026-12-14**
  On `OneShot` and `Streaming`, `feed` and `next_sentence` exist only as
  `SentenceSource` trait methods, while `next_line` is inherent: a
  caller that pulls lines imports the trait for `feed` alone. `Parser`
  has all three as inherent methods. Add the two to each source, the
  trait methods calling them. Additive. [envelope][draft]
  Landed for 0.4.0: both sources have the two as inherent methods that
  hold the bodies, and each `SentenceSource` impl calls them, as
  `Parser` does. The per-mode semantics are documented on each source
  and the trait docs keep the contract every implementor holds. The
  examples of the envelope crate drop the trait import; the two
  typed-crate examples keep the name, to show the re-export. Not as
  the card said: it is not purely additive for a caller, since a
  `use` of the trait that only served those calls becomes an
  `unused_imports` warning, which fails a build that denies warnings;
  the migration guide has the fix. `next_line` stays off the trait.
- [x] Name AIS version code 3 as edition 6 does **DONE 2026-12-14**
  `AisVersion::Future` and the Python `AisVersion.FUTURE` name code 3 of
  the Type 5 version indicator as edition 5 did, a future edition. ITU-R
  M.1371-6 Table 50 reads it as compliant with M.1371-6 or later, and the
  crate reads the ship type against edition 6. Rename the variant and
  the member, and decide the default of the Python `StaticAndVoyageA`
  constructor, `FUTURE` today. Breaking in marlin-ais and marlin-py, so
  it wants a breaking minor. [ais][draft]
  Landed for 0.4.0: `AisVersion::Itu1371v6` and `AisVersion.ITU1371V6`,
  with no alias for the old names; "or later" is in the doc comment, as
  for the two variants before it. Code 3 reads so for every station,
  whatever its age. `StaticAndVoyageA()` defaults `ais_version` to
  `ITU1371V1`, the wire code 0, as the other plain keywords default to
  theirs; it defaulted to code 3. The glossary gains "Edition" and "AIS
  version indicator". Not landed: a test that reads code 3 off the
  wire in Python, since no recorded sentence carries it; the vector
  that is read carries code 0. The enum stays `#[non_exhaustive]`.
- [x] Assemble TAG block groups in the envelope **DONE 2026-12-13**
  NMEA 0183 4.10 links lines into a group with `g:` (line number, total,
  group code). A parameter such as `s:` or `c:` is sent once for the
  group, so the second sentence of a group arrived with no source and
  no time, and the caller linked the lines. Landed:
  `TagBlockGroupAssembler` in `marlin-nmea-envelope` is fed every line
  and returns a group whole with its last line, as a `TagBlockGroup`
  that reads `s:` and `c:` across its lines; a line with no `g:` is
  answered as not grouped and is not copied. The lines of a group
  arrive in order, a group is known by its group code alone, two
  limits bound what is held (16 open groups, 16 lines in a group), and
  `tick` discards an open group past an age limit when one is set. A
  group that is given up is a `DiscardedGroup` with its cause and the
  lines it held, and every line fed is accounted for (ADR-0019).
  `grouping()` on `TagBlock` and `TagBlocks` reads a `g:` field as a
  `Grouping`, and `Line::tag_blocks()` gives the run of either kind of
  line. The Python bindings have the same: `marlin.envelope`
  `TagBlockGroupAssembler`, `Grouped`, `TagBlockGroup`,
  `DiscardedGroup`, `Grouping` and `EnvelopeGroupError`, with no
  dataclass mirror for any of them. A fuzz target, `tag_block_groups`,
  holds the accounting. Not landed: a TAG block
  checksum that mismatched does not void a group, as the standard rules
  (7.5); the group says whether every one matched (ADR-0006). The typed
  parsers do not use the assembler, which has a card of its own.
  Whether real feeds interleave the groups of two senders on one group
  code was not confirmed. [envelope]
- [x] Yield one error for a stream that starts inside a TAG block run **DONE 2026-12-13**
  A stream that started inside the first of several TAG blocks before a
  sentence yielded one `MalformedTagBlock` for each of them and the
  sentence with none: `Streaming` paired the cut TAG block's closing
  backslash with the next one's opening backslash. A well-formed lone
  TAG block run after the cut was lost the same way. Landed: two
  backslashes with nothing between them, followed by TAG block content,
  are read as the end of one TAG block and the start of the next, so
  the stream yields one error and then the line with the TAG blocks
  after the cut one. A backslash too many inside a run is read the same
  way. Two costs: a literally empty TAG block followed by junk yields
  two errors, where it yielded one; and when the TAG block after the cut
  one is malformed and stands directly before its sentence, the sentence
  is lost, as it is in a stream that is whole. The misread used to yield
  it with no TAG block. Not landed: an unclosed TAG block directly
  before a tagged sentence with no line end between them, which stays
  with the cancelled card "Keep the TAG block of a sentence that follows
  a cut one". No capture has two TAG blocks before one sentence, so only
  built input exercises the rule. [envelope]
- [x] Expose TAG block runs and lines in the Python bindings **DONE 2026-12-13**
  `marlin.envelope.RawSentence` had four `tag_block*` properties that
  read the last TAG block before the sentence, and no parser yielded a
  lone TAG block run. Landed: `RawSentence.tag_blocks`, a `TagBlocks`
  sequence of `TagBlock`, replaces the four (breaking, in 0.4.0, where
  three of them were new); `next_line()`, `lines()` and `parse_line()`
  yield `RawSentence | TagBlocks`, and iterating a parser still yields
  sentences only. `as_dict()` lists one dict for each TAG block, and
  the dataclass mirror holds the run as a tuple of `TagBlock` mirrors:
  `TagBlocks` has no mirror of its own, so the mirror has none of what
  it reads for the whole run (`bytes`, `source`, `unix_time`, `fields`,
  `checksums_ok`).
- [x] Support TAG blocks alone and several TAG blocks per sentence **DONE 2026-12-13**
  NMEA 0183 4.10 (7.4.3) allows several TAG blocks before one sentence, and
  TAG blocks with no sentence, which a group (`g:`) may include. The
  envelope carried the last TAG block of a sentence and skipped the
  others, and a lone TAG block run was skipped and its content lost.
  Landed: `RawSentence::tag_blocks` holds the whole TAG block run as a
  `TagBlocks`, each TAG block with its own checksum status, and replaces
  `tag_block` (breaking, in 0.4.0). A lone run is a `Line`, yielded by
  `next_line` on the three sources and by `parse_line`; `next_sentence`,
  `parse` and the typed parsers yield sentences only, as they did.
  `Streaming::clear()` counts a run that waits at the end of the buffer
  whole, where it counted its last TAG block. Not landed: linking the
  lines of a group, which is the card for TAG block groups, and the
  Python surface, which has a card of its own. No capture has two TAG
  blocks before one sentence.
- [x] Split a buffer into its KLV packets **DONE 2026-12-13**
  `decode` takes exactly one packet (ADR-0017), and the crate has no
  function that cuts a buffer holding several: a PES payload under
  SMPTE RP 217, or a file of recorded metadata. A caller cuts by hand at
  `TrailingBytes.offset`. Wanted: a step that reads only the 16-byte key
  and the outer length and yields each packet's bytes, so a packet that
  fails `decode` does not lose the ones after it. Decide first: what it
  yields for a key that is not the UAS Datalink one, whether it looks
  for the next `06 0E 2B 34` after bytes it cannot frame, and its
  Python shape. [marlin-klv][draft]
  Landed for 0.4.0 (ADR-0018): `marlin_klv::packets(input)` yields
  `Result<Packet, KlvSplitError>`, and `marlin.klv.packets(data, *,
  strict=False)` iterates `Packet` in Python. The three questions: a
  packet of any key is yielded, and the caller keeps those whose key is
  `UAS_LS_KEY`; bytes it cannot frame are yielded as a `KlvSplitError`
  that covers them (`NotAKey`, `Truncated`, `LengthOverflow`) and the
  walk goes on after them; Python iterates lenient by default, as the
  parsers do, and `strict=True` raises `KlvSplitError`. A `Truncated`
  runs to the next whole packet or to the end of the buffer. A caller
  that reads a stream in chunks stops at the first one and carries its
  bytes over. Not landed, by its nature: a scan that starts inside a
  packet whose value holds whole packets yields those, and an outer
  length that is too large and still fits the buffer takes the packets
  after it into one. The
  passages that said to cut at `TrailingBytes.offset` name `packets`.
  The message of `KlvDecodeError::BadKey` said "UL", which the
  glossary's new Key entry avoids, and now says "key".
- [x] Add a splitter that buffers a byte stream of KLV **CANCELLED 2026-12-13** no consumer has one; reopen when a caller cannot hold a unit whole
  `packets` takes one complete buffer. A splitter fed chunk by chunk,
  as the NMEA `Streaming` parser is, was left out when `packets` was
  designed: a PES payload, a datagram and a recorded file each arrive
  whole, and a caller that reads a stream in chunks stops at the first
  `Truncated` and carries its bytes over (ADR-0018). Two things it
  would take off that caller: the cap that gives up on a wrong outer
  length, and the carried bytes being scanned again with each chunk.
  [marlin-klv]
- [x] Keep the KLV decode fault order in one place **DONE 2026-12-13**
  The faults `decode` reports and their order are restated by hand in
  the `KlvDecodeError` doc, the `decode` doc, the crate doc,
  `docs/architecture.md`, the Python guide and README, the stub and the
  binding docstring. Two new variants on 2026-12-13 touched each one and
  the guide's order came out wrong. Make the `KlvDecodeError` doc the
  one ordered list; the others say what fails and point to it.
  Changelogs, ADRs and migration guides are records and stay as
  written. Do it before the next decode fault is added. [docs][draft]
  Landed: the one list is the `# Errors` section of `decode`, not the
  `KlvDecodeError` doc this card named. The order is behaviour of the
  function, and `precision_timestamp_us` returns the same type in a
  shorter order, stated in a section of its own. The list is numbered
  and starts with `Truncated` for an input shorter than the key, which
  three of the four old lists left out. Every other document names the
  four kinds of fault (the framing, the Tag 1 checksum, a repeated Tag 1
  or Tag 2, the Tag 2 timestamp) and links to the list; a ninth site,
  the `error` module line of `docs/architecture.md`, was found at
  review. The Python docs carry no order: they link to the Rust doc on
  docs.rs, a link that works once 0.4.0 is published. The nine `variant`
  strings stay in the stub, sorted by name. `GLOSSARY.md` gains fault
  and fault order. `encode` and `encode_to_bytes` got an `# Errors`
  heading too. No changelog entry: no ordered list was ever released.
- [x] Stop non-error Python conversions fabricating a member **DONE 2026-12-13**
  Five conversions map an unsupported variant to a stand-in member,
  which the field-state converters refuse to do: `PsxnSlot` to `IGNORED`,
  `PrdidDialect` to `UNKNOWN`, `PrdidData` to an empty `Raw`, `AisVersion`
  to `FUTURE`, and the `AisMessage` tag to `"unknown"`. Raise the
  unsupported-variant error there too. Decide `AisVersion` first: `FUTURE`
  may be the right reading of an edition the bindings do not name. The two
  `repr` arms (`'x'`, `"Unknown"`) only render. [py][draft]
  Landed: of the five, two were live. A `PrdidData` and an `AisVersion`
  the bindings have no member for raise the unsupported-variant error;
  `FUTURE` stays the reading of wire code 3, since the field has four
  codes and the enum names all four. The `AisMessage` tag raises too; its
  `"unknown"` never reached a caller, because the body conversion after
  it raised. The conversions of `PsxnSlot` and `PrdidDialect` to Python
  were unused and are deleted. The two `repr` arms name every known
  variant and do not raise: the dialect prints its Rust name and an
  unsupported slot prints `?`. Both reprs have a test. No test for the
  raises: no input reaches them. The nightly lint for omitted variants
  reports nothing in the bindings.
- [x] Raise RuntimeError for an unsupported variant in the Python bindings **DONE 2026-12-13**
  The bindings raise `ValueError` for a Rust variant they have no member
  for: the `unsupported_variant` helper and two inline copies, in
  `message_body_to_py` and where a `Nmea0183Message` becomes an object.
  `ValueError` says the caller passed a bad value, and callers write
  `except ValueError` around parsing, which hides a bug in the bindings.
  `RuntimeError` is the class for it. Change the helper, fold the two
  copies into it and update the README sentence. Changes the raised type,
  so it belongs in a breaking minor. Decided 2026-12-12. [py][ready]
  Landed: `unsupported_variant` raises `RuntimeError` and both copies go
  through it, so every such message names the variant. The conversion of
  a `Nmea0183Message` raises where the variant is still known, so
  `OwnedMessage` no longer has a member that stands for the failure.
  CHANGELOG under Changed, not marked breaking: the bindings name every
  variant of the crates they are released with, checked at each tag from
  v0.1.0 to v0.3.0 and at this change. No test: no input reaches the raise.
- [x] Move the append on a partial into `PartialMessage` **CANCELLED 2026-12-13**
  `AisReassembler::append_to_partial` writes four fields of the partial
  it found and reads two more, and touches one field of its own. A
  `PartialMessage::append` beside `has_key` and `discard_record` would
  hold that. Found in review on 2026-12-13 and not done: it moves five
  lines that have one caller, and nothing a caller or a test can see
  changes. Reopen if the append gains a second caller or a fifth field
  to update. [ais]
- [x] Decide whether a repeated fragment should discard its partial **CANCELLED 2026-12-13**
  A continuation fragment whose number was already taken (fragment 2
  again while 3 is expected) discards the partial in
  `AisReassembler::append_to_partial`, although ignoring it would let the
  message complete. A feed that merges two stations repeats fragments.
  Changes behaviour; measure first with the `OutOfOrder` discard records.
  Found while grilling the discard records. While there: the lookup is
  `position`, `get`, `get_mut` with three identical fallbacks, only to
  satisfy `clippy::indexing_slicing`; one `iter_mut` reshaping does it.
  [ais][draft]
  Decided 2026-12-13: the discard stays. IEC 61162-1:2007 (7.3.8) has
  a listener discard the whole message on an error in any of its
  sentences. Three real captures (9,358 sentences, 1,512 multi-fragment
  messages, all of two fragments) hold no fragment out of order, and a
  repeated fragment on an open partial needs a message of three or
  more. Ignoring every repeated fragment, as gpsd, libais and pyais do,
  can join two messages: X1 and X2 arrive, X3 and Y1 are lost, Y2 is
  ignored and Y3 completes X1+X2+Y3. Ignoring only a byte-identical one
  is safe but needs fragment boundaries in the partial and a place for
  the ignored fragment in the fragment accounting. A test now holds the
  rule and the glossary has **Out of order**. The premise was weak: each
  receiver assigns its own sequential ids, so a merged feed risks two
  messages on one key, which has a card of its own. The lookup became
  one `iter_mut` search.
  Reopen on an `OutOfOrder` discard record from a real feed whose fed
  fragment number was below the one expected.
- [x] Bound a KLV item by the outer length of its set **DONE 2026-12-13**
  `marlin_klv::decode` reads an item's value against the end of the
  input, not the end the outer BER length declares. Probed 2026-12-13: a
  set whose outer length is 11, with Tag 2 and then a Tag 1 whose value
  ends at byte 14, decodes when the checksum fits. The walk starts an
  item while its offset is below the declared end and never checks where
  the value ends; `frame` is the same in 0.3.0. Decide whether such an
  item is `Truncated` (the declared length cannot back it) and whether
  `precision_timestamp_us` follows. Bytes after the declared end are
  ignored today; say whether that stays. Breaking for `marlin-klv`, so
  it fits 0.4.0 if decided before release prep. [marlin-klv][draft]
  Landed for 0.4.0 (ADR-0017). The input to `decode` and to
  `precision_timestamp_us` is exactly one packet. Bytes after the end
  the outer length declares are `KlvDecodeError::TrailingBytes
  { offset, count }`, and an item whose length octets or value run past
  that end is `ItemOverrun { tag, offset }`. `Truncated` is left for an
  input shorter than the key or the outer length demands. The probed set
  is `TrailingBytes`: framing is reported in the order it is read, so
  `ItemOverrun` is reached only when the input ends at the declared end.
  Python raises `KlvError` with `variant` `"trailing_bytes"` or
  `"item_overrun"`. Not done, by decision: a function that cuts a buffer
  of several packets, which has a card of its own.
- [x] Read a repeated single-use ST 0601 tag as invalid **DONE 2026-12-13**
  Decided 2026-12-13 (ADR-0016), for 0.4.0. ST 0601.13-24 has a sender
  include each item once; no standard gives the receiver a rule. A typed
  tag that occurs more than once in a set becomes `Invalid(Unparsable)`
  with every occurrence kept in `unknown`, replacing "last readable
  wins". A repeated Tag 1 or Tag 2 fails the set with a new
  `KlvDecodeError::RepeatedTag`, and a set that does not end with Tag 1
  is `MissingChecksum`. Two commits: the typed tags, then the framing
  tags. [marlin-klv][ready]
  Landed for 0.4.0 (ADR-0016) in two commits. A scaled tag or Tag 65
  that occurs more than once is `Invalid(Unparsable)` with every
  occurrence in `unknown`, in wire order. A repeated Tag 1 or Tag 2 is
  `KlvDecodeError::RepeatedTag { tag }`, and a set whose final item is
  not a 2-byte Tag 1 is `MissingChecksum`. Several faults report the
  first of: framing, `MissingChecksum`, `BadChecksum`, `RepeatedTag` for
  Tag 1, then for Tag 2, `BadTimestamp`. `precision_timestamp_us` still
  returns the first Tag 2. Python raises `KlvError` with `variant`
  `"repeated_tag"`. Not done, by decision: enforcing Tag 2 as the first
  item, and a check in `encode` for Tag 1 or Tag 2 in `unknown`.
- [x] Give AIS ship type a typed representation of Table 53 **DONE 2026-12-12**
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
  Landed for 0.4.0 (ADR-0015): `ship_type` is `FieldState<ShipType>`
  with `code()`, `category()`, `hazard()` and `subtype()`, in Rust and
  in Python, read against Table 51 of edition 6 from the ITU text. The
  codes 100 to 255 are invalid. A code the table reserves keeps the
  ship category of its group (87 is a tanker), so that much of the
  asymmetry stays on purpose. Not modelled: second digit 0 against 9.
- [x] Reconcile PsxnLayout with the glossary's Layout **CANCELLED 2026-12-12** a rename is a break for little gain; reopen when someone misreads one sense for the other
  `GLOSSARY.md` defines Layout as the field count or bit length a
  decoder expects of a message. `PsxnLayout` in marlin-nmea-0183 uses
  the word for something else: which quantity each of the six `dataN`
  wire fields of a PSXN sentence carries. The two senses live in
  different places (the decoders' floors, and one proprietary
  sentence's configuration) and no doc uses both together. Found at
  review on 2026-12-12. [nmea-0183]
- [x] Align unit suffixes on numeric field names across the three crates **DONE 2026-12-12**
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
  Landed for 0.4.0 (ADR-0014): a primitive number in one fixed unit ends
  in a short token, `_deg`, `_m`, `_kn`, `_kmh`, `_mps`, `_s`, `_min`,
  `_ms` or `_us`. AIS `speed_over_ground_kn`, `course_over_ground_deg`
  and `true_heading_deg`; 0183 `speed_kn` and `tcpa_min`; KLV's nineteen
  fields in `_deg` and `_m`, `precision_timestamp_us()` and `TagInfo.unit`
  as the token. No unit newtypes and no alias for an old name. The TTM
  `distance`, `speed` and `cpa` keep their names, since the sentence
  gives their unit. PSXN's `roll_deg` and `pitch_deg` hold degrees under
  every layout, which changed what the decoder returns for a layout
  with the flag and a sine-encoded data field; the flag is
  `angles_in_degrees`.
  The Python repr labels and the spelling of identifiers are separate
  cards.
- [x] Mark the growing public structs non_exhaustive **DONE 2026-12-12**
  `AisMessage` became `#[non_exhaustive]` on 2026-12-10 so the next common
  field is not a breaking change. `RawSentence`, `TagBlock`, `St0601` and the
  AIS and 0183 message structs are not, so every future field (each new
  KLV tag, a second TAG block) is another breaking release. Marking them
  costs callers the struct literal and any pattern that names every field,
  so the types with no constructor need one first: `RawSentence`,
  `TagBlock` and the message structs. `St0601` has `St0601::new`. Breaking;
  once done, the ST 0601 tag card and the card for several TAG blocks
  become additive. [crates][draft]
  Landed: 28 structs marked and `clippy::exhaustive_structs` denied
  (ADR-0013); five closed value types not marked. Constructors only for
  `RawSentence`, `TagBlock` and `AivdmHeader`, the inputs of a public
  function; the message structs got none, since no caller builds one.
- [x] Check the stub Literal of error tags against the Rust match **CANCELLED 2026-12-12** review keeps them in step; reopen when a tag ships without its stub entry
  `EnvelopeError.variant` and `KlvEncodeError.variant` are `Literal`s in
  the public stubs, each a hand-kept copy of the tags the converter's
  match in `errors.rs` emits. Nothing compares the two, and the tag tests
  name the tags a third time. May not need doing: a binding and its stub
  change in one commit by rule, the lists hold eight and two tags, and a
  check needs the tags exposed at runtime or a test that reads Rust
  source. Found at the review of the unsupported-variant change.
  [py][draft]
- [x] Raise for an unknown error variant in every Python converter **DONE 2026-12-12**
  The Rust error enums are `#[non_exhaustive]`, so every binding converter has
  a fallback arm. `EnvelopeError` and `KlvDecodeError` map it to `variant =
  "other"`; `AisError` and `Nmea0183Error` to a plain `AisError` or
  `DecodeError`; `Nmea0183DecodeError` is never matched. `KlvEncodeError`
  raises the unsupported-variant `ValueError`, as a binding bug. Decided
  2026-12-10: raise everywhere. Scoped 2026-12-12: all five converters, and
  an unsupported envelope variant inside `AisError::Envelope` raises bare. Drop
  `"other"` from the `KlvError` stub, the one place that lists it, and make
  `EnvelopeError.variant` a `Literal`. No test can build such a variant.
  Unreachable from a published pair. After the lenient card. [py][ready]
  Landed: the five converters name every variant of their enum and raise
  the unsupported-variant `ValueError` for any other; `"other"` is gone
  from the `KlvError` stub and `EnvelopeError.variant` is a `Literal` in
  the public stub. The private `_core` stub keeps `str`, so the tag list
  is kept once among the stubs. No test: no input reaches the new arms.
- [x] Stop lenient iteration swallowing errors that are not MarlinError **DONE 2026-12-12**
  The default `for x in parser` discards every exception in all three
  iterators, whatever its type. Probed 2026-12-12: an auto-clock `AisParser`
  whose `time.monotonic_ns` raises loops forever and swallows
  `KeyboardInterrupt`, while `iter(strict=True)` raises it at once. Skip
  `MarlinError` only. One test holds it (AIS, the failing clock); the
  envelope and 0183 iterators have no other exception to reach. Document
  the rule on the `iter` stubs and in the README, which never state it.
  Lands before the unknown-variant card, which it makes visible. [py][ready]
  Landed: the three iterators skip a `MarlinError` and raise anything
  else; the rule is on the `iter` docstrings and in the bindings README.
  The test is the AIS one. Not held by a test: the same guard in the
  envelope and 0183 iterators, where restoring the old behaviour passes
  the suite.
- [x] Yield the fields of a sentence without allocating **CANCELLED 2026-12-12** no consumer needs it; reopen when a profile shows the field list or a target has no allocator
  `RawSentence::fields` is a `Vec<&[u8]>`, allocated for every sentence
  that has fields; the crate docs claimed no allocation on that path until
  2026-12-12. Removing it changes a public field (to an iterator over the
  fields, or a list of fixed capacity), so it is breaking, and the typed
  crates index `fields` throughout. May not be needed: no consumer has
  reported the cost, and the crates need `alloc` anyway. Short of that,
  sizing the `Vec` from the comma count would make it one allocation where
  it now grows as it fills, with no API change. [envelope][draft]
- [x] Yield a sentence after several TAG blocks in OneShot and parse **DONE 2026-12-11**
  NMEA 0183 4.10 (7.4.3) allows several TAG blocks before one sentence.
  `Streaming` yields the sentence with the last of them; `OneShot` and
  `parse` answer `MalformedTagBlock` and lose it, as 0.3.0's `OneShot` did,
  so the entry points disagree on valid input, and a relayed feed fed frame
  by frame loses every sentence. [envelope][ready]
  Landed: `parse` and `OneShot` yield the sentence with the last TAG block,
  as `Streaming` does; a malformed TAG block among them, or junk after
  them, stays `MalformedTagBlock`, and a fault in the sentence now gets
  its own error. No API change. Not landed: carrying every TAG block,
  which is the card for several TAG blocks per sentence.
- [x] Skip a TAG block that another TAG block follows in Streaming **DONE 2026-12-11**
  NMEA 0183 4.10 (7.4.3, 7.8) allows several TAG blocks before one sentence;
  a relay adds its own after them. Since the unreleased 0.4 work `Streaming`
  yields `MalformedTagBlock` for every TAG block but the last: one error per
  sentence on such a feed, where 0.3 gave none (compared 2026-12-11 over ten
  such sentences: 0 errors in 0.3.0, 10 now). [envelope][ready]
  Landed: a well-formed TAG block followed by another is skipped without an
  error, as in 0.3, and the sentence is yielded with the last one; several
  before a line end yield nothing. Not landed: carrying them all, and
  `OneShot` and `parse`, which still lose such a sentence; both are in the
  card for several TAG blocks per sentence.
- [x] Tell a whole TAG block from a cut datagram in Streaming::clear **CANCELLED 2026-12-11** the count is true and documented; reopen when a consumer reports false cut counts
  A caller that feeds one datagram, pulls every sentence and clears reads a
  count above zero as a datagram that ended inside a sentence or a TAG
  block. A datagram that ends with a whole TAG block and no line end gives
  the same count: the scanner cannot know whether its sentence is coming.
  The bytes were dropped unconsumed, so the count is true, and the rustdoc
  states the case. A fix needs a call by which the caller says the datagram
  ended. May not be needed: no capture ends a datagram that way. Reopen
  when a consumer that clears per datagram reports such counts.
  [envelope][draft]
- [x] Skip a TAG block with no sentence after it in Streaming **DONE 2026-12-11**
  NMEA 0183 4.10 (7.3, 7.4.3) allows a TAG block with no sentence after it.
  Since the unreleased 0.4 work `Streaming` yields `MalformedTagBlock` for a
  TAG block that closes before a line end; 0.3 skipped it. A feed that
  sends them would show as a run of errors. [envelope][ready]
  Landed: a well-formed TAG block followed by CR or LF is skipped without
  an error, as in 0.3. A malformed one, junk or another TAG block after
  the closing backslash, an unclosed TAG block and a stream that starts
  inside one stay `MalformedTagBlock`. Not landed: two TAG blocks before a
  line end still yield one error; that is in the card for several TAG
  blocks per sentence.
- [x] End the one-shot frame at the pull **DONE 2026-12-11**
  `OneShot` answers `None` for a frame with no whole sentence and keeps the
  bytes, so the next frame joins them: a truncated sentence takes the next
  one with it, a TAG block that never closes stops every later frame until
  one carries a `\`, and a frame that holds only a TAG block passes it to
  the next frame's sentence. [envelope][ready]
  Landed: a pull answers for the bytes fed since the last answer and
  releases them, with the error `parse` gives for them (ADR-0012); a frame
  that is blank or holds only well-formed TAG blocks yields `None`; `parse`
  reports junk after a TAG block as `MalformedTagBlock`. A pull between two
  halves of a frame now answers for each half on its own.
- [x] Remove or emit EnvelopeError::Truncated **DONE 2026-12-11**
  The variant is never constructed. Its rustdoc says `OneShot` returns it for
  an incomplete sentence, which yields `None`; the Python bindings map it to
  `"truncated"`. 0.2.0 removed two AIS variants for the same reason. Leaning
  remove: `Streaming::clear` returns the dropped byte count, which already
  signals a cut datagram. Breaking either way, so decide before the next
  breaking release. [envelope][draft]
  Landed: the variant is removed, and the Python bindings' arm for it.
  Not landed: `Streaming::clear` does not cover `OneShot`, where a frame
  with no whole sentence still takes the next one with it. Carried into
  `TODO.md` as "End the one-shot frame at the pull".
- [x] Expose the nmea-0183 field helpers for downstream proprietary decoders **CANCELLED 2026-12-10** no downstream decoder needs them and publishing freezes their shape; reopen when one asks
  The crate docs promise an extension story: a downstream crate builds
  its own enum and delegates to the public per-sentence decoders. A
  decoder for a sentence this crate does not know still needs the
  field-level primitives (number, letter code, paired coordinate, text),
  and those live in a private `util` module (its doc line used to
  claim it was public; corrected with the field-state work). The
  `FieldState` producers (`number`, `code`, `text`, `paired`,
  `reference_target`) landed there in 0.3.0 as `pub(crate)`; the
  shared-crate trait surface settled on no construction helper in
  `marlin-field`, so publishing means freezing these producers' shape.
  May not be needed: no downstream user has asked, and nexus decodes
  nothing proprietary beyond PSXN and PRDID, which this crate already
  covers. [marlin-nmea-0183][draft]
- [x] Generate each binding class from one field list **CANCELLED 2026-12-10** saves typing, not drift; reopen when a batch of message types arrives
  A field of a binding class is written 5 times in `bindings/python/src/ais.rs`
  and `src/nmea.rs`: the `#[pyclass]` struct, the `#[pyo3(signature = ...)]`
  list, the `#[new]` parameters, the `Self { ... }` body, and the `From<Rust…>`
  impl. One `macro_rules!` invocation listing each field once can generate all
  of it; tried 2026-10-03 on `SarAircraftPositionReport`, clean under the
  crate's clippy lints, same behaviour on Python 3.9 and 3.13. Defaults must be
  captured as `$($default:tt)::+`, not `$default:expr`, or the Python text
  signature shows `...`; a default like `-1` needs another form. Untried on the
  classes that carry a sum type (`PositionReportA`, `StaticDataB24B`;
  ADR-0009). May not be
  worth doing: the compiler already catches a field missing from the struct
  literal or the `From` impl, so this saves typing, not drift. Revisit when a
  batch of new message types arrives. Split from "Write each Python message field once per layer". The KLV
  side repeats the twenty scaled tags in the `St0601` binding macro, the
  `marlin.klv` stub and the `klv_encode` fuzz generator; a test keeps the
  binding's property set in step with the codec's tag registry. [py][draft]
- [x] Simplify the three-step lookup in `AisReassembler::append_to_partial` **CANCELLED 2026-12-10** folded into "Decide whether a repeated fragment should discard its partial", which changes the same function
  `position` → `get(idx)` → `get_mut(idx)` with three identical
  `else { return Err(ReassemblyOutOfOrder) }` fallbacks exists only to dodge
  `clippy::indexing_slicing`. Review of 7ba309f suggested one `iter_mut()`
  `position`-plus-`remove` reshaping. Judgement call: the current form is clippy
  clean and the fallbacks are unreachable, so re-check whether the ceremony
  still bothers anyone before doing the work.
- [x] Add a present-field enumeration view to marlin-klv St0601 **CANCELLED 2026-12-10** the tag registry covers enumeration; reopen when a consumer asks
  Ergonomic convenience only, no wire semantics: a `present()` / `items()`
  view yielding the tags a decoded set actually carries, so consumers stop
  reflecting over `raw_*` attribute names. Deferred — not codec territory and
  the suite has no precedent for enumerating a decoded value's fields (you read
  named fields, as with `AisMessage`). Do it for ergonomics if/when wanted,
  the same way the AIS parser helpers exist for ergonomics. Once the G1 tag
  registry landed, consumers can already enumerate against the authoritative
  table instead of a naming convention.
- [x] Add a checksum-free KLV structural reader if faulty senders appear **CANCELLED 2026-12-10** no real stream has failed strict decode; reopen when one does
  Only if real streams arrive with absent/bad BCC or foreign framing that
  strict `decode` rejects: a clearly-named, separate reader (Rust first, then
  a Python binding) that walks UL + BER-TLV and yields raw `(tag, value)`
  items WITHOUT verifying the checksum — never a mode of `decode`. Tension:
  this relaxes the crate's strict-by-default contract, and every other
  iterator in the suite surfaces validation errors as `Err` and recovers
  rather than surrendering the guarantee. If built, first extract the shared
  TLV walk (see the decode/precision_timestamp dedup task) so this is not a
  fourth copy, and have it report the checksum outcome rather than silently
  dropping it. Hopefully unnecessary; bosun keeps a local fallback meanwhile.
- [x] Let Python callers construct marlin-klv unknown tags **CANCELLED 2026-12-10** no encode-side use; reopen when one appears
  The `St0601.unknown` PyO3 getter is read-only, so Python can decode and
  round-trip unknown tags but cannot build a set with unknown tags from
  scratch. Add a setter (or an `add_unknown(tag, value)` method) if a
  Python encode-side use case needs it.
- [x] Dedupe decode/precision_timestamp item-walk in marlin-klv **CANCELLED 2026-12-10** eight shared lines remain now that `frame()` is shared; reopen when a third walker is added
  `st0601.rs::decode` and `st0601.rs::precision_timestamp` both walk
  the TLV item list with near-identical loops. A shared helper is the
  obvious cleanup, but a walker over borrowed item slices can hit a
  borrow-checker lifetime trap when a second such method tries to
  delegate to it. Prototype the extraction before committing to it.
- [x] Expose the repeat indicator on decoded AIS messages **DONE 2026-12-10**
  No decoded type carries the repeat indicator (bits 6-7 of the payload),
  so a caller that compares relayed copies of one broadcast reads the bits
  itself. Add it to `AisMessage` or to each body. Wanted by ais-ingest,
  which does not wait for it. [ais][ready]
  Landed: `AisMessage::repeat_indicator`, read once in `decode_message`
  so `Other` carries it too; `AisMessage` is `#[non_exhaustive]`, and the
  dispatcher needs 8 bits; `AisMessage.repeat_indicator` in the Python
  bindings.
- [x] Add Streaming::clear to discard buffered bytes **DONE 2026-12-10**
  A datagram caller feeds one datagram, pulls every sentence, and must
  drop what is left so a truncated datagram never joins the next sender's
  bytes. `Streaming` has no way to do that today, and `OneShot` yields only
  the first sentence of a datagram. Needed by ais-ingest v1.
  [envelope][ready]
  Landed: `Streaming::clear()`, which also drops a queued
  `BufferOverflow`, keeps the allocation and returns the unconsumed
  bytes it dropped, and `StreamingParser.clear()` in the Python bindings.
- [x] Expose the TAG block checksum status on RawSentence **DONE 2026-12-10**
  The envelope accepts a sentence whose TAG block checksum mismatches
  (ADR-0006) and reports it only as a `tracing` debug event, and only with
  that feature on. `RawSentence::tag_block` carries the content without its
  `*hh`, so a strict caller cannot re-check it. Add a `tag_block_checksum_ok`
  flag or surface the `*hh` so callers can reject or log on their own terms.
  Non-breaking if added as a new field behind the existing shape. [envelope][draft]
  Landed: `RawSentence::tag_block` is a `TagBlock` with `checksum_ok`
  beside `content`, computed with or without the `tracing` feature;
  `tag_block_checksum_ok` in the Python bindings. Breaking after all,
  since the status sits with the content it describes.
- [x] Parse NMEA 4.10 TAG blocks in marlin-nmea-envelope **DONE 2026-12-10**
  `RawSentence.tag_block` is raw bytes; consumers parse `c:` (Unix seconds)
  themselves. A typed TAG block (`c:`, `s:`, `d:`, `g:`, `n:`, `r:`, `t:`) removes
  that code. Independent of AIS; own feature.
  Landed: `TagBlock::source()` for `s:`, `unix_time()` for `c:` and
  `fields()` for every `(code, value)` pair, all parsed on request. The
  other five codes are read through `fields()`; a typed reader for one
  is an added method when a caller needs it.
- [x] Keep the TAG block of a sentence that follows a cut one **CANCELLED 2026-12-10** no capture shows the input
  In `Streaming`, an unclosed TAG block directly followed by a tagged
  sentence with no line end between them yields two `MalformedTagBlock`
  and the sentence with `tag_block: None`: the second backslash is taken
  as the close of the first block. Resuming at the closing backslash
  after an orphaned TAG block would give one error and keep the TAG
  block, but a genuine orphaned TAG block would then yield two errors.
  Reopen if a capture or an ais-ingest report shows TAG blocks cut with
  no line end before the next tagged sentence. Found in the review of the
  Streaming resync rule. 2026-12-11: the same input arises when a stream
  opens inside any TAG block but the last of a sentence. 2026-12-13: that
  second input landed, as the card "Yield one error for a stream that
  starts inside a TAG block run"; the first stays cancelled.
  [envelope][draft]
- [x] Stop Streaming losing sync for good inside a TAG block **DONE 2026-12-10**
  `scan` (`marlin-nmea-envelope/src/streaming.rs`) looks for a TAG block's
  closing `\`, the sentence's `*` and the two checksum digits across line
  ends. A stream that starts inside a TAG block yields nothing more, with
  no error (0 of 7,544 messages on a capture started 9 bytes in), and a
  truncated line takes the next good one. Fix: CR, LF, `$`, `!` or `\`
  ends an unfinished attempt in all three places, and scanning resumes at
  that byte. Each abandoned attempt yields one existing error
  (`MalformedTagBlock`, `MissingChecksumDelimiter` or
  `InvalidChecksumDigits`); an orphaned TAG block is no longer silent.
  Needed by ais-ingest v1. [envelope][ready]
  Landed: the rule in `scan` for the TAG block, the sentence body and the
  checksum digits, one error per abandoned attempt, a test that cuts a
  tagged stream at every byte of its first line, and the 0.4 migration
  guide.
- [x] Reject reserved bytes in a sentence body in parse_sentence **CANCELLED 2026-12-10** one-shot has no sync to lose
  Streaming ends an attempt at `$`, `!` or `\`, so it does not yield a
  sentence with one of them in a field; one-shot still accepts it, because
  `parse_sentence` takes any byte before `*`. Not aligned: the datagram
  gives one-shot the boundary, and rejecting would drop sentences whose
  checksum verifies. Reopen if a consumer reports the same bytes accepted
  in one source mode and refused in the other, or if strict checking is
  added to `parse_sentence` for another reason. Found while grilling the
  Streaming resync rule. 2026-12-11: the same holds for CR and LF in a
  field, and for `$`, `!`, CR and LF in a TAG block's content.
  [envelope][draft]
- [x] Report each partial the reassembler discards **DONE 2026-12-10**
  `AisReassembler` discards a partial in four ways and says too little:
  replacement is silent, timeout and eviction both queue
  `ReassemblyTimeout`, and none gives a fragment count. Queue one
  `AisError::ReassemblyDiscarded(DiscardedPartial)` per discard, with
  `cause` (`Replaced`, `TimedOut`, `Evicted`, `OutOfOrder`), `fragments`,
  `channel` and `sequential_id`; remove `ReassemblyTimeout`.
  `feed_fragment`'s result speaks for the fed fragment only. Holds: fed =
  completed + errored + discarded + held. Breaking; no feature flag.
  Absorbs "Report slot-full eviction under its own error". Wanted by
  ais-ingest. [ais][ready]
  Landed: the record for all four causes, `ReassemblyTimeout` removed, the
  accounting tested in the crate and by the `ais_reassembler` fuzz target,
  ADR-0011 and the 0.4 migration guide, then `held_fragments()` and the
  rename of `in_flight()` to `held_partials()`.
- [x] Report slot-full eviction under its own error, not ReassemblyTimeout **DONE 2026-12-10**
  `AisReassembler::open_partial` queues `AisError::ReassemblyTimeout` when
  the slot cap evicts the oldest partial, although no time passed. The two
  evictions are told apart only by whether `with_timeout_ms` was set. A
  separate variant (or one `ReassemblyEvicted { reason }`) would name the
  cause; `AisError` is `non_exhaustive`, so adding one is not breaking for
  matchers, but the Python `ReassemblyError` message text would change.
  Found while grilling the reassembly clock change. [ais][draft]
  Landed inside "Report each partial the reassembler discards": an eviction
  is a `ReassemblyDiscarded` record with `DiscardCause::Evicted`.
- [x] Run every fuzz target in the fuzz-release recipe **DONE 2026-10-09**
  `just fuzz-release` ran the envelope, the three AIS targets and
  `nmea_0183_decode`; `klv_decode` and `klv_encode` (added for 0.3.0)
  were missing, and the release checklist says to run that recipe before
  any tag push. Both joined at the same one-hour budget and the full set
  ran once for 0.3.0 (the seven targets in parallel, one CPU-hour each):
  2.45 B executions in all (envelope 149 M, ais_armor 785 M,
  ais_bit_reader 142 M, ais_parser 25 M, nmea_0183_decode 681 M,
  klv_decode 417 M, klv_encode 251 M), zero panics, zero sanitizer hits,
  zero artifacts. [ci][0.3.0]
- [x] Give every crate error type a crate or operation prefix **DONE 2026-10-09**
  The workspace names its error enums three ways: crate prefix
  (`AisError`, `Nmea0183Error`), operation prefix (`DecodeError` in
  marlin-nmea-0183) and bare `Error` (marlin-klv, marlin-nmea-envelope).
  Pick one convention and apply it everywhere. The operation prefix
  pairs naturally with the `EncodeError` the field-state work adds to
  marlin-klv, whose `Error` is already changing shape in 0.3.0, so that
  release is the natural moment. Decided 2026-10-08: it rides 0.3.0 in
  its own short design round. The marlin-klv encode work landed first
  (2026-10-08) with `EncodeError` named under today's operation-prefix
  convention beside the bare `Error`; the round renames whichever side
  the convention does not match. Landed 2026-10-09 as the crate prefix,
  with an operation word where a crate has two (ADR-0010):
  `EnvelopeError`, `KlvDecodeError`, `KlvEncodeError` and
  `Nmea0183DecodeError`; `AisError` and `Nmea0183Error` unchanged;
  `PsxnLayoutParseError` became `ParsePsxnLayoutError` to match its two
  `ParseUtc*Error` siblings. Python exception names unchanged.
  docs/architecture.md carried the old names until the 0.3.0 doc sweep.
  [workspace][0.3.0]
- [x] Add a three-way sentinel reading across all AIS types **DONE 2026-10-08**
  Landed as the field state (ADR-0008) in 0.3.0, across all three decoder
  crates: every field the wire can put in a non-value state is a
  `FieldState<T>` in marlin-ais, marlin-nmea-0183 and marlin-klv, with the
  raw code inside the invalid and sender-error states; the AIS timestamp is
  `FieldState<Timestamp>` with codes 61–63 as `PositioningStatus`; the two
  0183 status-field smells closed with the 0183 migration (an empty status
  byte is not available; GGA quality of two or more bytes is invalid, never
  a sentence failure); KLV reads the ST 0601 sentinel as a sender error.
  Nothing deferred: the typed `ShipType` and the readable duplicate KLV tag
  were never part of this card and keep their own.
  value / not available / invalid on every numeric field, with a typed timestamp
  (codes 60–63) folded in. Requested by nexus; deferred from the Type 9/21 feature
  because it changes every field type (breaking) and revises the sentinel policy,
  which today says the raw code is not exposed. ADR-0001 records it. Needs its
  own grill before any code. The same design covers two 0183 status-field
  smells: an empty RMC status byte decodes to the fabricated
  `DataStatus::Other(0)` instead of not available, and GGA fix quality treats
  an empty field as `Invalid` but fails the sentence on two or more bytes.
- [x] Stop tracked docs from mentioning untracked documents **DONE 2026-10-06**
  Sixty rustdoc, README, test, tooling and example comments cite the local
  requirements document by section, two test comments cite local design
  specs, and TODO.md cites local tickets and the glossary. None of those
  documents are in git, so no reader of the repository can follow them. Drop
  or restate each, track the glossary, record the two rationales that have
  no other home (advisory TAG block checksum, saturating past-end bit reads)
  as ADRs. Enforced at review, not by a committed check, which would have to
  name the documents itself. Landed: ADR-0006 and ADR-0007, the glossary
  tracked, every mention restated or dropped, and `.gitignore` no longer
  names agent files that the local exclude list already covers. [docs]
- [x] Remove the never-constructed Type24Part enum **DONE 2026-10-06**
  `Type24Part` was defined in `static_data_b.rs` and re-exported from `lib.rs` but
  never constructed: dispatch uses `StaticDataB::{PartA, PartB, Reserved}`.
  Removal is breaking; the Type 9/21 branch declined it on 2026-10-02 in favour
  of this card. Removed in the still-open 0.2.0 Unreleased window, beside the
  `AisError::UnknownMessageType` removal.
- [x] Make `just py-ci` self-sufficient **DONE 2026-10-04**
  `just py-ci` failed on a fresh checkout: `maturin` and `pyright` came from
  PATH and the virtualenv had neither. Every Python recipe now runs its tools
  as `{{py}} -m <tool>` from one virtualenv, `.venv` at the repo root by
  default (the one CI and `pyrightconfig.json` use), and `just py-setup`
  creates it and installs the `dev` extra, which now includes `maturin`.
  Another interpreter: `just py_venv=/abs/path py-setup py-ci`; run that way
  on Python 3.9 and 3.13. `bindings/python/.venv` (uv, no pip) is no longer
  used by any recipe. The CI workflow installs the same `dev` extra list,
  read from `pyproject.toml`; it still runs its steps inline, not through
  `just py-ci`.
- [x] Write each Python message field once per layer **DONE 2026-10-03**
  A field was written about 11 times across three
  layers. What landed: the public stubs are checked against the runtime by
  `mypy.stubtest` (its own card); `marlin.dataclasses` converts with
  one generic converter that pairs a binding class with the dataclass mirror
  of the same name, guarded by
  `bindings/python/tests/unit/test_dataclass_agreement.py`, so adding a message
  there is one dataclass and one `__all__` entry; docs and comments
  say "binding class" and "dataclass mirror". Not done: the binding
  class still writes each field 5 times (its own card), and the stubs stay
  hand-written because no stub generator fits (PyO3's is experimental and
  rejects function-declared modules, `pyo3-stub-gen` needs Python 3.10 against
  our `abi3-py39`). [py]
- [x] Gate the Python stubs with mypy.stubtest **DONE 2026-10-03**
  `just py-type-check` and the CI type-check job run
  `python -m mypy.stubtest marlin --ignore-missing-stub` with
  `bindings/python/stubtest-allowlist.txt`. Of the 475 findings (Python 3.13,
  mypy 1.20.2), 346 went by declaring constructors as `__new__`, 55 by marking
  every binding class `@final` (which also cleared the 55 `@disjoint_base`
  findings), and 18 by making `__eq__` positional-only. Removing the `__init__`
  noise exposed one real disagreement: the stubs for `Gga`, `Vtg`, `Hdt`, and
  `Unknown` marked constructor parameters keyword-only where the runtime takes
  them positionally; the stubs now follow the runtime. The allowlist has two
  entries: `marlin.ais.ClockMode` (a two-value `Literal` alias reported as "is
  not a Union") and, on Python 3.9 only, `marlin.aio.AsyncIterator`. The second
  forces `--ignore-unused-allowlist`, so a stale entry is not reported. [py]
- [x] Fix pre-existing marlin-py stub/export gaps **DONE 2026-07-07**
  Found during the radar-sentence review.
  Two unrelated pre-existing drifts surfaced while adding HDG/TTM/TLL:
  (1) `bindings/python/python/marlin/_core.pyi` `Nmea0183Parser.next_message`
  return-type union omits `Gll` and `Rmc` (present on `__next__` and the public
  alias, missing only here). (2) `bindings/python/python/marlin/dataclasses.py`
  `__all__` omits `Gll`, `Rmc`, and `UtcDate` (classes exist and are used but
  aren't exported). Both are latent-only (no runtime break today). Small fix.
- [x] Export marlin.klv tag registry + UAS_LS_KEY **DONE 2026-07-07**
  Codec-owned metadata, exposed so consumers stop re-deriving it. Rust:
  `tags()` / `tag_number()` / `tag_name()` + `TagInfo`, macro-generated from
  the `scaled_tags!` table (drift-free) plus Tag 2 and Tag 65. Python:
  same three functions + `TagInfo`, and the `UAS_LS_KEY` module constant.
- [x] Investigate pyright errors in test_context_managers.py, test_envelope.py **DONE 2026-07-07**
  Ran project pyright (`standard` mode): found 24 errors across three files.
  Root cause of the possibly-unbound findings: parser `__exit__` stubs typed
  `-> bool` (the Rust always returns `false`), so pyright assumed exceptions
  might be suppressed → with-body vars possibly-unbound. Fixed at the root by
  typing all 8 `__exit__` stubs `-> Literal[False]`. `test_envelope.py`
  optional-access narrowed with `assert s is not None`; the intentional
  frozen-property assignment got a scoped `# pyright: ignore`. Also caught +
  fixed 11 self-introduced pyright errors in `test_radar.py` (missing
  `isinstance(msg, Ttm)` narrowing — mypy passed but pyright standard flagged
  it). Pyright now 0 errors; mypy --strict + 181 pytest still green.
- [x] Add a bindings/python Rust fmt/clippy CI gate **DONE 2026-07-06**
  `bindings/python` is workspace-excluded (root `Cargo.toml`:
  `exclude = ["fuzz", "bindings/python"]`), so `just ci` never runs
  `cargo fmt --check` / `cargo clippy -D warnings` against its Rust
  source. Needs its own recipe/CI step.
- [x] Gate the fuzz crate Rust with fmt + clippy **DONE 2026-07-06**
  Same workspace-exclusion gap as the bindings crate. Added
  `just fuzz-fmt-check` / `fuzz-lint` (wired into `just ci`) plus fmt +
  clippy steps in the `ci.yml` check job. Runs on stable — nightly is
  only needed to run the fuzzer, not to lint the harnesses.

---

## Status sections retired 2026-12-10

These sections of `TODO.md` predate the card format. They are kept as
written; each open item was carried into `TODO.md` as a card or closed
here.

### Crate status at a glance

State per crate; test counts live in `just ci` and `just py-ci` output,
not here, so they cannot go stale.

| Crate | State |
| --- | --- |
| `marlin-field`         | ✅ **Feature-complete** — `FieldState<T>` with the five states, `Kind`, `RawCode`, `Invalid`; `no_std` without `alloc`; first released in 0.3.0 |
| `marlin-nmea-envelope` | ✅ **Feature-complete** — framing, checksum, `Parser` as the one runtime source mode (ADR-0005) |
| `marlin-nmea-0183`     | ✅ **Feature-complete** — GGA, GLL, HDG, HDT, RMC, TLL, TTM, VTG, PSXN, PRDID; every optional field a `FieldState` since 0.3.0 |
| `marlin-ais`           | ✅ **Feature-complete** — Types 1/2/3, 5, 9, 18, 19, 21, 24A/24B, reassembly keyed on `(channel, sequential_id)` with clock-based timeout, `AisFragmentParser` wrapper, fuzz coverage; every optional field a `FieldState` since 0.3.0 |
| `marlin-klv`           | ✅ **Feature-complete** — ST 0601 decode and fallible encode, scaled tags as `FieldState<f64>` in engineering units since 0.3.0 |
| `marlin-py` (Python bindings) | ✅ **Feature-complete** — mirrors the four decoders and `marlin.field.FieldState`, dataclass mirrors, stubs checked by mypy, pyright and stubtest |

---

### `marlin-nmea-envelope`

#### Done

- [x] `SentenceSource` trait with GAT for zero-copy borrows
- [x] `OneShot` (datagram) + `Streaming` (TCP/serial) — one shared nom parser core
- [x] `Parser` enum for runtime dispatch without `Box<dyn>` (0.2.0: implements `SentenceSource`; the only mode enum in the workspace, ADR-0005)
- [x] TAG block recognition (`\...*hh\`) with advisory checksum (ADR-0006)
- [x] `$P…` proprietary detection → `talker = None`
- [x] `pub fn parse(&[u8])` convenience entry point
- [x] `#![no_std]` with `extern crate alloc`
- [x] `tracing` feature gate (off by default)
- [x] Full rustdoc, README
- [x] cargo-fuzz target (60 s smoke run: 3.97 M execs, 0 panics)
- [x] 7 golden-file fixtures under `tests/fixtures/`

#### Remaining (non-blocking polish)

- [x] Owned `RawSentence::to_owned()` → `RawSentence<'static>` (future work) **CANCELLED 2026-12-10** no consumer asks; reopen when one needs an owned sentence
- [x] `criterion` benchmark suite (nice-to-have) **CANCELLED 2026-12-10** no performance question is open
- [x] Dedicated `no_std` compile-test CI job **CANCELLED 2026-12-10** carried into `TODO.md` as "Build the lib crates for a target without std in CI"
- [x] Optional `serde` feature behind a flag (post-v1.0) **CANCELLED 2026-12-10** no consumer asks; the notes below stand
  Covers the wire types of every crate, including the `marlin-ais` structs (not
  only the envelope). nexus maps into its own model by hand and does not need it
  (noted 2026-10-02).
  `marlin-field` gains the feature in the same change: the message structs
  cannot derive without it (noted 2026-10-08).
- [x] `arbitrary` derive for `RawSentence` (helps structure-aware fuzzing of higher crates) **CANCELLED 2026-12-10** reopen when a fuzz target needs structured input

---

### `marlin-nmea-0183`

#### Done

- [x] `Nmea0183Message` enum (non_exhaustive) with `Unknown(RawSentence)` variant
- [x] `DecodeError` (non_exhaustive, thiserror, per-field-index reporting)
- [x] **GGA** — fix quality, satellites, HDOP, altitude, geoid, DGPS fields
- [x] **VTG** — pre-2.3 + 2.3+ forms; `VtgMode` with every recognized indicator
- [x] **HDT** — true heading
- [x] **HDG** — magnetic heading, deviation and variation as signed degrees (`E` positive) (added v0.1.4 2026-07-07)
- [x] **TTM** — radar/ARPA tracked target, `AngleReference` / `DistanceUnits` / `AcquisitionType` / `TargetStatus` enums, optional NMEA 3.0 trailing fields (added v0.1.4 2026-07-07)
- [x] **TLL** — radar/ARPA target position with optional trailing fields (added v0.1.4 2026-07-07)
- [x] **PSXN** — install-configured 6-slot layout (`PsxnLayout`), `PsxnSlot` variants including TSS sine-encoded roll/pitch, `FromStr` for legacy `"rphx1"` strings
- [x] **PRDID** — two dialect structs (`PitchRollHeading`, `RollPitchHeading`) + `PrdidDialect::Unknown` strict default emitting `PrdidData::Raw`
- [x] `UtcTime` with ms resolution
- [x] Coordinate decode (ddmm.mmmm + hemisphere → signed decimal degrees)
- [x] `DecodeOptions` with `with_psxn_layout` / `with_prdid_dialect` builders
- [x] `decode` (default options) + `decode_with` (explicit options)
- [x] `Nmea0183Parser<P>` generic wrapper (0.2.0: the crate's own `Parser` enum removed, wraps the envelope's instead, ADR-0005)
- [x] `Nmea0183Error` unified error
- [x] Per-sentence `decode_*` functions public (extension points)
- [x] Full rustdoc, README

#### Remaining (non-blocking)

- [x] **RMC** — recommended minimum (UTC + date + position + speed + course + magnetic variation), pre-2.3 / 2.3+ / 4.10+ forms (added v0.1.1 2026-05-08)
- [x] **GLL** — geographic position with validity status and optional 2.3+ mode (added v0.1.1 2026-05-08)
- [x] Additional NMEA sentences: GSA, GSV, ZDA, DBT, MWV **CANCELLED 2026-12-10** carried into `TODO.md` as "Decode GSA, GSV, ZDA, DBT and MWV in marlin-nmea-0183"
- [x] Golden-file fixtures from real receivers (synthetic today) **CANCELLED 2026-12-10** carried into `TODO.md` as "Add golden fixtures from real NMEA 0183 receivers"
- [x] Example program under `examples/` showing log-file replay **CANCELLED 2026-12-10** the READMEs carry quickstarts; reopen when a user asks

---

### `marlin-ais`

#### Done

- [x] `AisError` (non_exhaustive, thiserror) — envelope/armor/wrapper/payload variants plus the two reassembly variants `ReassemblyOutOfOrder` and `ReassemblyTimeout`, all emitted. `UnknownMessageType` (never emitted; unrouted types go to `Other`) and `ReassemblyChannelMismatch` (unreachable once partials are keyed on channel) removed in 0.2.0
- [x] `armor::decode` + `armor::decode_char` — ASCII-to-6-bit alphabet per IEC 61162-1
- [x] `BitReader<'a>` — `u(n)`, `i(n)` (two's-complement at field width), `b()`, `string(chars)` (AIS Table 47), `remaining()`
- [x] Past-end reads yield saturating zeros (panic-free contract, ADR-0007)
- [x] `AivdmHeader` + `parse_aivdm_wrapper` — fragment count, sequential id, channel, payload, fill bits; `is_own_ship` distinguishes `!AIVDM` from `!AIVDO`
- [x] **Type 1/2/3** — `PositionReportA` + `NavStatus` + `ManeuverIndicator` + `rate_of_turn: Option<RateOfTurn>` (a measured rate, or `NoIndicator(TurnDirection)` for ±127; 0.2.0 fix: ±127 used to decode as ±720 °/min) + lat/lon/COG/heading sentinels → `None`
- [x] **Type 5** — `StaticAndVoyageA` + `AisVersion` + `Eta` + per-sub-field sentinels, 424-bit payload
- [x] **Type 9** — `SarAircraftPositionReport` + `AltitudeSensor`: altitude and SOG as whole-unit `Option<u16>`, 168 bits, ITU-R M.1371-5 Annex 8 §3.7, Table 59 (0.2.0)
- [x] **Type 18** — `PositionReportB` with Class B capability flags
- [x] **Type 19** — `ExtendedPositionReportB` (Class B extended position report with static tail: name, ship type, dimensions, EPFD). 312 bits, ITU-R M.1371-5 Annex 8 §3.17, Table 71
- [x] **Type 21** — `AidToNavigationReport` + `AtonType` (32 codes, Table 74): variable length 272–360 bits, name joined with its optional extension, ITU-R M.1371-5 Annex 8 §3.19, Table 73 (0.2.0)
- [x] **Type 24A / 24B** — `StaticDataB24A` + `StaticDataB24B` + `decode_static_data_b` dispatcher (routes on part-number field). Part B `extent: Type24BExtent` is dimensions, or the mother-ship MMSI for an auxiliary craft (`98MIDxxxx`, ADR-0002), and `epfd` is decoded (0.2.0)
- [x] Shared `Dimensions` + `EpfdType` + `trim_ais_string` helpers; public `sentinel` wire codes and `is_auxiliary_craft_mmsi` (0.2.0, ADR-0001)
- [x] **`AisMessage` wrapper + `AisMessageBody` enum + top-level `decode_message` / `decode`** — `AisMessage { is_own_ship, body }`; bit-level `decode_message(bits, total_bits, is_own_ship)` primitive; `decode(&RawSentence)` single-fragment convenience; routes Type 1/2/3/5/9/18/19/21/24A/24B to typed variants, everything else (reserved Type 24 parts and unknown msg_type values) to `Other { msg_type, raw_payload, total_bits }`
- [x] **Multi-sentence reassembly** (`AisReassembler`) — fragment buffers keyed on `(channel, sequential_id)` for every lookup (0.2.0 fix: continuation fragments used to match on sequential id alone, so the same id live on A and B lost both messages); in-order enforcement; bounded-slots eviction (`DEFAULT_MAX_PARTIALS = 16`) plus optional clock-based TTL via `with_timeout_ms`/`tick(now_ms)` (caller owns the clock and the reassembler stores the last tick, ADR-0004 — keeps sans-I/O + `no_std`); `VecDeque<AisError>` pending-queue so multiple simultaneous evictions each surface one `ReassemblyTimeout`
- [x] **`AisFragmentParser<P>` generic wrapper** — mirrors `Nmea0183Parser` pattern (0.2.0: the crate's own `Parser` enum removed, wraps the envelope's instead, ADR-0005); composes envelope → `parse_aivdm_wrapper` → `AisReassembler` → `armor::decode` → `decode_message` into a single `feed`/`next_message` loop; surfaces reassembly timeouts between fragments. `tick(now_ms)` passthrough drives the reassembler clock for time-based expiry
- [x] **cargo-fuzz targets** — `ais_armor`, `ais_bit_reader`, `ais_parser`. 15 s smoke runs each: 9 M / 1.5 M / 1.25 M executions, zero panics. `just fuzz-smoke-all` and `just fuzz-release` wrap up the set

#### Remaining (non-blocking)

- [x] Golden-file fixtures from real AIS feeds (aishub / marinetraffic public samples) **CANCELLED 2026-12-10** carried into `TODO.md` as "Add golden fixtures from real AIS feeds"
  Source material kept outside the repo: `~/devel/j/captures/kystverket-2026-10-02.nmea`
  (Kystverket open feed, 203 s, 9 047 lines, 174 single-sentence Type 21, 0 Type 9;
  NLOD licence, attribution required). The 2026-09-22 capture (465 Type 21) is
  gone. The Type 9/21 feature ships gpsd BSD vectors only (2026-10-02).
- [x] Example program decoding an AIVDM log **CANCELLED 2026-12-10** the READMEs carry quickstarts; reopen when a user asks

---

### Open API design questions

#### Resolved

- [x] **Proprietary sentence address parsing (`$PSXN`, `$PRDID`).** `RawSentence::talker: Option<[u8; 2]>`; for `$P…`, `talker = None`, `sentence_type` carries the full address including `P`.
- [x] **PSXN — install-configured layout, not fake subtypes.** `PsxnLayout` + `PsxnSlot` with TSS sine-encoded variants; `FromStr` for legacy Python config strings.
- [x] **PRDID — two dialects + strict-default.** `PrdidDialect::Unknown` (default) emits `PrdidData::Raw`.

#### Open

- [x] **Checksum enforcement policy.** [envelope][ready] **CANCELLED 2026-12-10** carried into `TODO.md` as "Add a checksum policy to the envelope Parser"
  Today's parser is strict. Legacy devices emit `*00` as a "checksum disabled" sentinel or omit the checksum entirely. Decided 2026-10-07 during the field-state design: the knob lives on `marlin_nmea_envelope::Parser` only, strict by default; a relaxed parser yields a mismatching or unverifiable sentence as `Ok(RawSentence)` with `checksum_ok = false`. The typed crates (0183, AIS) never re-check and carry no knob of their own; typed messages do not gain a `checksum_ok` field. KLV `decode` never gets a knob (see the checksum-free reader card). Still to pick when built: whether `*00` is treated as "unverified" only under the relaxed policy (option A) or always (option B). Not urgent — matters at TCMS integration.

- [x] **`Error::Truncated` activation.** **CANCELLED 2026-12-10** carried into `TODO.md` as "Remove or emit EnvelopeError::Truncated"
  Variant defined but never emitted. Current behavior: partial `OneShot` buffers return `None`. For explicit "datagram truncated" signalling, add `flush()` on `OneShot`. Low priority; UDP callers handle by timeout today.

---

### Documentation / infra

- [x] Workspace `README.md`
- [x] Per-crate `README.md` (envelope, nmea-0183, ais)
- [x] `justfile` for common recipes
- [x] GitHub Actions CI (build + test + clippy + fmt + doc + MSRV 1.82 + 30 s fuzz smoke)
- [x] Per-crate `CHANGELOG.md` for the Rust crates (envelope, nmea-0183, ais), starting at 0.1.0. The Python binding's CHANGELOG already lives at `bindings/python/CHANGELOG.md`.
- [x] `docs.rs` metadata (`package.metadata.docs.rs`) for feature-aware docs at publish time

---

### `marlin-py` (Python bindings)

#### Done

##### Core surface

- [x] Scaffold: PyO3 0.27 + maturin, `cdylib` named `_core`
- [x] Error hierarchy: `MarlinError` → `{Envelope,Decode,Ais,Reassembly}Error`
- [x] Envelope: `RawSentence`, `OneShotParser`, `StreamingParser`, `parse()`
- [x] NMEA typed: `Nmea0183Parser`, `Gga/Gll/Hdg/Hdt/Rmc/Tll/Ttm/Vtg/Psxn/Prdid/Unknown`,
      enums, `DecodeOptions`, per-sentence extension-point functions
- [x] AIS typed: `AisParser` (three clock modes), `AisMessage`, all
      message variants (Types 9 and 21 added in 0.2.0; field-level sum
      types flattened per ADR-0003), `BitReader`

##### Ergonomics

- [x] Context manager support (`__enter__` / `__exit__`) on every parser
      (`with OneShotParser() as p:`, `with StreamingParser() as p:`,
      `with Nmea0183Parser.streaming() as p:`, `with AisParser.streaming() as p:`)
- [x] Async iterator helpers in `marlin.aio`: `aiter_sentences`,
      `aiter_nmea_messages`, `aiter_ais_messages` for `asyncio.StreamReader`
- [x] `@dataclass`-style frozen mirrors in `marlin.dataclasses` with
      `to_dataclass(msg)` dispatcher — JSON / msgspec / dataclasses-asdict
      friendly. Covers all typed runtime classes: envelope RawSentence, NMEA
      Gga/Gll/Hdg/Hdt/Rmc/Tll/Ttm/Vtg/Psxn/Prdid/Unknown, AIS message
      variants (Types 9 and 21 included), and AisMessage
      wrapper. Enums serialize as integer values.

##### Quality + tooling

- [x] `.pyi` stubs, `py.typed`, mypy --strict CI gate
- [x] pytest unit + golden round-trip + hypothesis panic-freedom
- [x] CI: wheels for Linux x86_64/aarch64, macOS universal2, Windows x86_64

##### Documentation + examples

- [x] Six example programs (four core demos + stdin reader + live AIS dashboard)
- [x] `bindings/python/GUIDE.md` — usage guide covering streaming, asyncio
      integration, per-protocol filtering, context managers, and dataclass
      serialization
- [x] `bindings/python/CHANGELOG.md` following Keep-a-Changelog format

#### Deferred (post-v0.1)

- [x] PyPI publish (name reservation, release workflow). Distribution name: `marlin-py` (the bare `marlin` was taken by an unrelated project). Published 2026-04-28: [marlin-py 0.1.0 on PyPI](https://pypi.org/project/marlin-py/). Trusted Publishing via GitHub OIDC; future tag pushes auto-publish through `.github/workflows/python-bindings.yml`
- [x] JSON / msgspec helper submodule **CANCELLED 2026-12-10** the dataclass mirrors cover it; reopen when a user asks
- [x] Structure-aware fuzzing integration (once Rust crates gain **CANCELLED 2026-12-10** reopen when a fuzz target needs structured input
      `arbitrary::Arbitrary` derives)

---

### Pre-release checklist (v0.1.0 → published)

Must complete before publishing to crates.io:

- [x] One CPU-hour fuzz run on each of `envelope`, `ais_armor`, `ais_bit_reader`, `ais_parser`, zero findings. Completed 2026-04-28: 2.69 B total executions across the four targets (envelope 306 M, ais_armor 1.79 B, ais_bit_reader 341 M, ais_parser 251 M), zero panics, zero sanitizer hits, zero artifacts. Re-run with `just fuzz-release` before any future tag push.
- [x] Replace synthetic fixtures with ≥ 5 real captures per sentence / message type. Document source of each in fixtures README **CANCELLED 2026-12-10** carried into `TODO.md` as the three golden-fixture cards
- [x] **Validate PSXN decoder against real captures.** Implementation matches legacy Python semantics but hasn't been cross-checked against a live Seapath/MRU feed. Candidates: `$PSXN,10,...` with known roll/pitch/heave; `$PSXN,11,...` quality-0 variant; any TCMS source using an `sqh` layout **CANCELLED 2026-12-10** carried into `TODO.md` as "Validate the PSXN decoder against a live capture"
- [x] **Validate PRDID dialects against real captures.** Dialect orderings come from public integration guides and TSS/Teledyne convention reading. Need live samples from each hardware type **CANCELLED 2026-12-10** carried into `TODO.md` as "Validate the PRDID dialects against live captures"
- [x] Validate AIS decoders against real AIVDM captures — specifically lat/lon sign handling and 27/28-bit signed coordinate edge cases **CANCELLED 2026-12-10** carried into `TODO.md` as "Add golden fixtures from real AIS feeds"
- [x] MSRV double-check: whole workspace compiles on 1.82 (verified 2026-04-28)
- [x] Curate fuzz corpus down to a small regression suite; commit it. Lives at `fuzz/seeds/<target>/`; auto-bootstrapped on every `just fuzz`
- [x] Resolve remaining open API questions (checksum policy, `Error::Truncated`) so we don't ship with breaking changes imminent **CANCELLED 2026-12-10** carried into `TODO.md` as the checksum policy and `EnvelopeError::Truncated` cards
- [x] Reserve final crate names on crates.io. Published 2026-04-28: [marlin-nmea-envelope 0.1.0](https://crates.io/crates/marlin-nmea-envelope), [marlin-nmea-0183 0.1.0](https://crates.io/crates/marlin-nmea-0183), [marlin-ais 0.1.0](https://crates.io/crates/marlin-ais)
- [x] Tag `v0.1.0`, draft release notes from commit history. **Tag created locally, not pushed; awaiting fuzz-release pass.**

---

### Out of scope for v0.1.0

Tracked here so we don't forget:

- AIS message types beyond 1/2/3/5/9/18/19/21/24A/24B
- AIS Type 24 part-A/part-B pairing (higher-layer concern)
- Additional NMEA sentences (GSA, GSV, ZDA, DBT, MWV, etc.)
- NMEA 2000 (entirely separate protocol; would be a new crate)
- Encoding / serialization (v0.1 is read-only)
- WASM target verification
- `no_std` embedded profile verification on bare-metal target
