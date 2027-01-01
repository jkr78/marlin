# Envelope fixtures

Golden-file test inputs for `marlin-nmea-envelope`. Each file is a
byte-exact NMEA 0183 payload; corresponding assertions live in
`../golden.rs`.

Envelope fixtures may be synthetic. The higher-layer crates
(`marlin-nmea-0183`, `marlin-ais`) test against recorded sentences as
well.

In the repository the golden tests of the Python bindings read every
`.nmea` file here as well, and hold what each layer decodes from it in
golden files of their own under `bindings/python/tests/golden/`. A file
added here, or changed so that a layer decodes something else, fails
those tests until `just py-golden-regenerate` writes the golden files
again.

## Catalogue

| File | Purpose | Source |
| --- | --- | --- |
| `01_gga_basic.nmea` | The workspace's sample GGA: `$GPGGA` with CRLF terminator and 14 fields (two trailing empty) | The example of a GGA in Dale DePriest, "NMEA data", as [archived on 2002-10-28](https://web.archive.org/web/20021028013430/http://www.gpsinformation.org:80/dale/nmea.htm). All rights reserved by its author; the sentence is quoted as printed. |
| `02_hdt_no_terminator.nmea` | `$INHDT` with **no** terminator — the UDP-datagram case | Synthetic |
| `03_aivdm_encapsulation.nmea` | `!AIVDM` encapsulation sentence with CRLF: the workspace's sample Type 1 sentence | Synthetic: no source is known. A Type 1 position report (MMSI 244708736). Its position, course over ground and timestamp are those of the widely copied `!AIVDM,1,1,,A,133m@ogP00PD;88MD5MTDww@2D7k,0*46`; the MMSI, navigational status and radio status differ. |
| `04_rmc_lowercase_checksum.nmea` | `$GPRMC` with the checksum rendered in **lowercase** hex | Synthetic: the RMC example of DePriest's page (row 01), with its checksum in lower case |
| `05_stream_mixed_terminators.nmea` | Three back-to-back sentences terminated by CRLF / LF / CR respectively | Synthetic |
| `06_tagged_sentence.nmea` | `\c:1577836800*58\$GPGGA...` — NMEA 4.10 TAG block with valid checksum | Synthetic (timestamp tag format per IEC 61162-450) |
| `07_streaming_with_garbage.nmea` | Garbage bytes → `$GPGGA` → more garbage → `$INHDT` (streaming-recovery test) | Synthetic |

> **Note on fixture 07:** the "garbage" bytes deliberately avoid `$`, `!`
> and the backslash, since each starts an attempt (`$` for data, `!` for
> encapsulation, the backslash for a TAG block). One of them embedded in
> otherwise-garbage bytes would yield one error for the attempt it
> starts (`MissingChecksumDelimiter`, or `MalformedTagBlock` for a
> backslash) — this is correct parser behavior, just rarely what tests
> want.

## Checksum verification

Every sentence's declared checksum (the two hex digits after `*`) equals
the XOR of the body bytes between the start delimiter and `*`, exclusive
of both. The golden tests parse each fixture with the checksum required,
so a byte changed in a body, or a checksum changed in value, fails the
test of its fixture. The tests of fixture 06 assert the checksum of its
TAG block as well.

No checksum tells `$` from `!`, or an upper-case checksum letter from a
lower-case one, and none covers a terminator or the garbage bytes of
fixture 07. The tests pass with such a change, unless one of them
asserts the byte or the byte now starts an attempt (see the note on
fixture 07).
