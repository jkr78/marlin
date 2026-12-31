# marlin

A Rust library suite for parsing NMEA 0183 and AIS (AIVDM/AIVDO) messages and
for encoding and decoding MISB ST 0601 KLV.

**Sans-I/O.** No sockets, no async runtime, no file handles — bytes in via
`feed`, parsed values out via `next_sentence` / `next_message`. The same
parser serves UDP datagrams, TCP streams, serial ports, file replay, and
unit-test byte slices.

## Crates

| Crate | Purpose | Status |
| --- | --- | --- |
| [`marlin-field`](./crates/marlin-field) | `FieldState<T>`: the decoded-field state type shared by the decoders | feature-complete |
| [`marlin-nmea-envelope`](./crates/marlin-nmea-envelope) | NMEA 0183 framing, checksum, TAG block recognition | feature-complete |
| [`marlin-nmea-0183`](./crates/marlin-nmea-0183) | Typed NMEA sentence decoders (GGA, GLL, HDG, HDT, RMC, TLL, TTM, VTG, PSXN, PRDID) | feature-complete |
| [`marlin-ais`](./crates/marlin-ais) | Typed AIS message decoders + multi-sentence reassembly | feature-complete |
| [`marlin-klv`](./crates/marlin-klv) | MISB ST 0601 (KLV) encoder/decoder | feature-complete |

`marlin-nmea-0183` and `marlin-ais` are siblings; both depend on
`marlin-nmea-envelope` but not on each other. `marlin-klv` is a
standalone crate with no dependency on `marlin-nmea-envelope` — KLV is
not NMEA-framed. `marlin-field` is the leaf under all three decoders,
which re-export its `FieldState<T>` from 0.3.0; `marlin-nmea-envelope`
does not depend on it.

Every decoded field the wire can put in a non-value state is a
`FieldState<T>`: a value, an over-range bound, not available, a sender
error or invalid, with the raw code kept inside the two error states.
`value()` reads it as an `Option<T>`. A field's value never fails a
message; a decode fails for a structural reason only. Porting from
0.2.0: [`docs/migration-0.3.md`](./docs/migration-0.3.md).

## Supported messages

### NMEA 0183 (non-AIS)

Typed decoders for these sentence types, regardless of talker prefix
(`GP` for GPS-only, `GN` for multi-GNSS fixes, `IN`, `HE`, etc.):

- **GGA** — GPS fix data: time, position, fix quality, satellites,
  HDOP, altitude, geoid separation, DGPS metadata
- **GLL** — geographic position with UTC time, validity status, and
  optional 2.3+ mode indicator
- **HDG** — magnetic heading with deviation and variation as signed
  degrees (`E` positive, `W` negative)
- **HDT** — true heading
- **RMC** — recommended minimum: UTC time + date + position + speed
  + course + magnetic variation, with validity status; pre-2.3, 2.3+
  with mode indicator, and 4.10+ with nav status all decode through
  one path
- **TLL** — radar/ARPA target position: target number, latitude,
  longitude, name, UTC time, status
- **TTM** — radar/ARPA tracked target: distance, bearing, speed,
  course, CPA, TCPA, name, status, acquisition type
- **VTG** — course over ground and speed: course (true and magnetic),
  speed (knots and km/h), mode indicator; both pre-2.3 and 2.3+ forms
- **PSXN** — Seapath / Kongsberg attitude with six install-configurable
  data fields (roll, pitch, heave, sine-encoded variants)
- **PRDID** — TSS / Teledyne motion in either pitch-roll-heading or
  roll-pitch-heading dialect

Anything else surfaces as `Unknown` carrying the framed `RawSentence`,
still parsed at the envelope layer (talker, type, checksum, TAG block)
so you can route it to your own decoder.

### AIS (AIVDM/AIVDO)

Typed decoders for these ITU-R M.1371 message types:

- **Type 1, 2, 3** — Class A position reports (lat/lon, COG, SOG,
  heading, navigational status, manoeuvre indicator, ROT, transmit power)
- **Type 4, 11** — base station report and UTC and date response (UTC
  date and time, lat/lon, EPFD, transmission control)
- **Type 5** — Class A static and voyage data (name, IMO, callsign,
  ship type, dimensions, ETA, draught, destination)
- **Type 9** — SAR aircraft position report (altitude, SOG in whole
  knots, lat/lon, COG, altitude sensor)
- **Type 18** — Class B position report
- **Type 19** — Class B extended position report (position + name +
  ship type + dimensions)
- **Type 21** — aid-to-navigation report (AtoN type, name with its
  optional extension, label, lat/lon, dimensions, EPFD, off-position
  and virtual flags)
- **Type 24 part A** — Class B static data: vessel name
- **Type 24 part B** — Class B static data: callsign, ship type,
  vendor ID and manufacturer ID (two readings of one field), dimensions
  (or mother-ship MMSI for an auxiliary craft), EPFD, VDES capabilities
- **Type 27** — AIS satellite message (navigational status, lat/lon, SOG
  in whole knots, COG in whole degrees, position latency)

Multi-fragment messages reassemble across `!AIVDM` sentences. Other
types surface as `Other` carrying the raw bit buffer for downstream
decoding.

### MISB ST 0601 (KLV)

Sans-I/O encoder and decoder for the UAS Datalink Local Set
(`marlin-klv`). 20 scaled tags:

- **Platform** — heading, pitch, roll, true airspeed
- **Sensor** — latitude, longitude, true altitude, horizontal field of
  view, vertical field of view, relative azimuth, relative elevation,
  relative roll
- **Slant range**
- **Target width**
- **Frame center** — latitude, longitude, elevation
- **Target location** — latitude, longitude, elevation

Framing tags: Tag 2 (precision timestamp, mandatory), Tag 65 (LS
version), Tag 1 (16-bit BCC checksum, mandatory, last). A set that
repeats Tag 1 or Tag 2, or does not end with Tag 1, fails to decode.
Unknown tags round-trip verbatim, those of 128 and above included,
which take two bytes or more on the wire; a known tag with the wrong
wire length is `Invalid` on its field and keeps its bytes on the same unknown-tag
path instead of failing the set, and so is a scaled tag or Tag 65 that
occurs more than once in a set, with every occurrence kept. Every scaled
tag is a `FieldState<f64>` in engineering units, with the ST 0601
sentinel on a signed tag read as a sender error carrying the raw code.

`decode` takes exactly one packet. `packets` splits a buffer that holds
several, a PES payload or a file of recorded metadata, into its packets
first, and yields a packet of any key.

`marlin-klv` is the suite's first **encoder** — every other crate here
is decode-only, and `encode` is fallible: a value outside its tag's
range is an error, not pulled into range. Its only sibling dependency is
`marlin-field`; KLV is not NMEA-framed, so it does not sit on
`marlin-nmea-envelope`.

## Python bindings

`marlin-py` ships a Rust-backed Python interface to the four decoder
crates, with `marlin.field.FieldState` carrying every decoded field,
plus async iterator helpers and frozen dataclass mirrors for
serialisation. See [`bindings/python/`](./bindings/python) for install
steps, the usage guide ([`GUIDE.md`](./bindings/python/GUIDE.md)), and
runnable examples.

## MSRV

Rust 1.82 for the crates. A build of the Python bindings from source
needs Rust 1.85.

## License

Dual-licensed under MIT OR Apache-2.0.
