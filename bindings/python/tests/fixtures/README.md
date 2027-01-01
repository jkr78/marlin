# Test fixtures

Raw NMEA byte streams read by the golden tests in `tests/golden/`. They
come from two places: the envelope fixtures of the Rust crate, and the
`ais/` directory here.

## The envelope fixtures

The bindings keep no copy of them. Three golden-test files
(`tests/golden/test_{envelope,nmea,ais}_fixtures.py`) read every `.nmea`
file of `crates/marlin-nmea-envelope/tests/fixtures/` in place, each
verifying a different layer of the parsing stack against the same input.
The catalogue of that directory's README names each file and its source.
The tests of the examples (`tests/unit/test_examples.py`) read two of
the files by name.

A file changed there changes what these tests read, and a file added
there needs a golden JSON from each of the three: see the last paragraph
of this page.

## `ais/`

AIS-only vectors read by `tests/golden/test_ais_fixtures.py` alone. Each
file holds one or more public test sentences, by default from the gpsd
project's `test/sample.aivdm`; the expected values in the matching golden
JSON were checked against gpsd's `test/sample.aivdm.chk` when the file
was added. The source column names any other origin.

| file | source | contents |
|------|--------|----------|
| `01_type9_gpsd.nmea` | gpsd `test/sample.aivdm` | Type 9 SAR aircraft position reports T9-1 (MMSI 111265591) and T9-2 (MMSI 111232511) |
| `02_type21_gpsd_extension.nmea` | gpsd `test/sample.aivdm` | Type 21 AtoN report T21-1 (MMSI 123456789), two fragments, 346 bits, 12-character name extension |
| `03_type21_gpsd_overlong.nmea` | gpsd `test/sample.aivdm` | Type 21 AtoN report T21-2 (MMSI 4000003), two fragments, 368 bits (over the 360-bit maximum); the decoder keeps the embedded `@` in the name |
| `04_type21_short.nmea` | pyais `tests/test_decode.py` (MIT), test `test_issue_46_b`; its issue 46 quotes the sentence from a reporter's records | 268-bit Type 21 (MMSI 995036013, `STDB CUT 2`), four bits below the 272-bit floor: the RAIM, virtual-AtoN and assigned-mode flags and the spare bit are missing; the message fails, so the golden is `[]` |
| `05_type4_gpsd.nmea` | gpsd `test/sample.aivdm` | Type 4 base station report (MMSI 3669702), 2007-05-14 19:57:39, a surveyed position |
| `06_type11_gpsd.nmea` | gpsd `test/sample.aivdm` | Type 11 UTC and date response (MMSI 304137000), 2009-05-22 02:22:40; the gpsd line has receiver fields after its checksum, which the file leaves out |
| `07_type4_gpsd_invalid_codes.nmea` | gpsd `test/sample.aivdm` | Type 4 (MMSI 972158237) with a year and a position outside their ranges, a month that is not available, EPFD code 14 and spare bits that are not zero; gpsd's `.chk` gives the raw codes `10196-00-24T09:57:37Z`, 123070132 and 65599231 |
| `08_type27_gpsd.nmea` | gpsd `test/sample.aivdm` | Type 27 AIS satellite message (MMSI 236091959) of 96 bits, which gpsd calls the only one of that length in more than 25 million messages; repeat indicator 1, where the standard asks for 3 |
| `09_type27_gpsd_overlong.nmea` | gpsd `test/sample.aivdm` | Type 27 (MMSI 206914217) handed over at 168 bits, a full slot, which gpsd calls the more common; the decoder reads the first 96 bits, and the spare bit is set |

The gpsd test data is distributed under the BSD-2-Clause licence. gpsd's
`COPYING` states: "Compilation copyright is held by the GPSD project. All
rights reserved." and lists the SPDX short identifier `BSD-2-Clause`; the
per-contributor copyright lines are in that file. The licence text:

>
> Redistribution and use in source and binary forms, with or without
> modification, are permitted provided that the following conditions are
> met:
>
> 1. Redistributions of source code must retain the above copyright
>    notice, this list of conditions and the following disclaimer.
> 2. Redistributions in binary form must reproduce the above copyright
>    notice, this list of conditions and the following disclaimer in the
>    documentation and/or other materials provided with the distribution.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
> IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO,
> THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
> PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR
> CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
> EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
> PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
> PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
> LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
> NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
> SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

pyais, the source of the one sentence of `04_type21_short.nmea`, is
distributed under the MIT licence: "Copyright (c) 2019 M0r13n".

Regenerate every golden with `just py-golden-regenerate` (sets
`MARLIN_REGENERATE_GOLDENS=1`) and review the diff before committing.
