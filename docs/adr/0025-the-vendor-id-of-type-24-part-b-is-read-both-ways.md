# The vendor ID of Type 24 Part B is read both ways

Type 24 Part B has a 42-bit field that identifies the unit. Edition 2
of ITU-R M.1371 (2006), which introduced the message, and edition 3
call it the vendor ID and give `@@@@@@@` as its default, so a station
built to them sends seven characters of text: `TRUEHDG`, `GARMIN@`,
`COMAR@@`. Edition 4 (2010) kept the first 18 bits as three characters,
the manufacturer's mnemonic code, and made the other 24 a 4-bit unit
model code and a 20-bit unit serial number. Editions 5 and 6 keep that
layout, and edition 6 names the field the manufacturer ID (Table 78).

[ADR-0021](0021-marlin-ais-reads-every-station-against-one-edition.md)
reads every station against the newest edition. It rests on an edition
taking its new fields from bits that were spare, so that a station of
an earlier edition reads as a default. Edition 4 did not do that here:
it gave a second meaning to bits that stations were already filling
with text. Stations of both kinds are on the air, and a Type 24 carries
no AIS version indicator. Read as edition 6 alone, every unit that
sends `TRUEHDG` has unit model code 1 and unit serial number 295175.
Read as text alone, a unit that sends the mnemonic code `SMT`, model
code 1 and serial number 479239 has the vendor ID `SMTE5@G`.

From 0.4.0 `StaticDataB24B` carries both readings of the field, every
time. `vendor_id` is the seven characters, as before. `manufacturer_id`
is a `ManufacturerId` with the members `mnemonic_code`,
`unit_model_code` and `unit_serial_number`. This field is the one
exception to the single reading of ADR-0021.

Four rules go with it:

- The crate does not say which reading the station meant. No test on
  the bits tells: the last four characters of `SMTE5@G` are printable,
  and a unit model code of 0 comes from text as well (`COMAR@@`). The
  doc comments give the signs a client can use, and the client judges.
- Each member has its own field state, as each is a wire field. The
  mnemonic code is not available on all-padding. Unit model code 0,
  which Table 78 does not use, and unit serial number 0 are not
  available: each is the member's share of the all-`@` field that
  editions 2 to 5 gave as not available, which stays not available
  under the third rule of ADR-0021. A station that sends its mnemonic
  code alone (`RAY@@@@`) then reads as that code with the other two
  members not available.
- A name follows a meaning. `vendor_id` keeps the name of the editions
  that defined the text, and `manufacturer_id` takes the name edition 6
  gives the field. Table 78 calls the field and its first 18 bits by
  nearly one name, "manufacturer ID" and "manufacturer's ID", so the
  member is `mnemonic_code`, after the table's description of it.
- The mnemonic code is not checked. Table 78 asks for the
  manufacturer's NMEA mnemonic code; NMEA assigns codes that hold a
  digit, and the crate holds no register of them.

## Consequences

`StaticDataB24B` has two fields over the same 42 bits, and for any one
station one of them is not what the station meant. A client that shows
or stores the identification has to choose, or keep both.

From a station that sends text, `unit_model_code` and
`unit_serial_number` are values that mean nothing. A serial number that
many stations share is the sign of such a station.

A unit whose serial number is 0 reads as not available.

A `StaticDataB24B` built by hand in Python can hold a vendor ID and a
manufacturer ID that no 42 bits give. The crate has no AIS encoder, so
nothing reads the pair back.

## Considered options

- One reading, as ADR-0021 has it for every other field:
  `manufacturer_id` replaces `vendor_id`. A client that wants `EHDG`
  back packs a 4-bit and a 20-bit number into four 6-bit characters.
  The test data of pyais and of gpsd, counted on 2026-12-15, shows why
  that is too much to ask. Of the 138 stations in pyais
  `tests/nmea-sample`, 22 send all `@`, one clearly sends the three
  fields of edition 4 (`SMT`), and nearly all the others send a name
  (`TRANSAS`, `COMAR`, `TRUEHDG`). Of the 28 in gpsd
  `test/daemon/ais-nmea-type6-fid55.log`, more than half send the
  three fields (`SRT`, `THA`, `NVC`) beside `TRUEHDG`, `GARMIN` and
  `COMAR`.
- The three members as fields and the text from a method on
  `ManufacturerId`.
  It holds the same information with no two fields over the same bits.
  The dataclass mirror of the Python bindings would need the 6-bit
  character table a second time, and the reading that much of the
  traffic needs would be the harder one to reach.
- A guess: a list of known text IDs, or text when the last four
  characters are printable. Neither holds, and a wrong guess would hide
  the reading the client needs.
- One field state for the whole field, `FieldState<ManufacturerId>`
  with plain members, not available when all 42 bits are zero. It
  matches the one not-available value editions 2 to 5 state. `RAY@@@@`
  would then be a value that holds unit model code 0, which the table
  does not use.
- Unit model code 0 as invalid, as a reserved EPFD code is. Every
  station that sends an all-`@` field, and every one that sends its
  mnemonic code alone, would carry an invalid code for sending the
  default.
