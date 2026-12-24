# A 0183 floor follows traffic, as an AIS floor does

Through 0.3.0 `decode_gga` required the 14 fields of a GGA, and no rule
said how a floor of `marlin-nmea-0183` is set. RMC, VTG and GLL took
the sentence of an edition before 2.3, which has no mode. TLL and TTM
took fewer fields than their layout. GGA, HDT, HDG, PSXN and PRDID took
the whole of theirs.

A capture of a Saab R4 AIS transponder in the regression logs of gpsd
has 12 GGA sentences, each of 13 fields with a checksum that verifies:
`$GPGGA,130711,5012.790800,N,00806.879600,W,2,,,,,,,*6A`. Each was a
message failure.

NMEA 0183 version 3.01, the edition read for this decision, defines no
such GGA. It writes the sentence with 14 fields, and says "Null fields
may be present in the sentence and shall always be used if data for
that field is unavailable" and "Listening devices shall use only
correct sentences". Its one clause on the length of a sentence is
about fields that a later edition adds: listeners "should determine
the end of the sentence by recognition of `<CR><LF>` and `*` rather
than by counting field delimiters".

The Saab does not write an older edition. Its RMC in the same capture
is one field short in the middle:
`$GPRMC,130711.00,A,5012.790800,N,00806.879600,W,0.5,3.0,010611,,A*6A`
has one field in the place of the variation and its direction, then
the mode. The sender miscounts its delimiters.

From 0.4.0 a 0183 floor is set as an AIS floor is (ADR-0008), by what
senders write:

- A floor is the shortest field count that an edition of the standard
  defines, or that a sender is seen to write in a sentence whose
  checksum verifies.
- A floor is lowered on that evidence and on no other. HDT, HDG, PSXN
  and PRDID keep theirs.
- The checksum has to show the count. Two field delimiters cancel in
  it, so a sentence that ends in two empty fields has the same
  checksum without them. The bytes of a capture are the sender's; a
  sentence printed in a document may have lost such an end.
- A floor never parts a number from its defined field (ADR-0033) and
  never splits a paired field.
- A decoder reads by position. A field past the end of the sentence is
  read as an empty field, and the decoder does not guess which field a
  short sentence left out. An empty field is not available, but for
  the reference target of TTM and TLL, which it makes `Value(false)`.

The floor of GGA is 13: the sentence may end before the ID of the
differential reference station. A GGA of 12 fields is a message
failure.

The 13 fields of the Saab have one reading whichever field its sender
left out, since the seven after the quality are all empty. A GGA of 13
fields with text in the last is read by position:
`…,545.4,M,46.9,M,0138` has an age of 138 s and no station.

The floors of TLL, at 5 of the 9 fields its decoder reads, and of TTM,
at 12, which ends before the reference target, are older than this
rule and cite no evidence. They stay, because a higher floor fails
sentences that decode today. Neither is a precedent.

Consequences: a GGA of 13 fields, which was a message failure,
decodes, and `NotEnoughFields` for a GGA expects 13.
`marlin-nmea-0183` reads a sentence that the standard does not call
correct. A sender that leaves a field out before the end is read by
position all the same, and no floor catches it: the RMC of the Saab
has 11 fields, the count of an edition before 2.3, and decodes with an
invalid variation and no mode. The Saab's own position was never lost
at 14 fields, since the GLL and the RMC of the same second carry it. A
capture with a GGA of 12 fields would lower the floor again, which
breaks no caller.

## Considered options

- **14 fields, held by a test**: the standard, and what minmea, go-nmea
  and OpenCPN do, by their source. Not chosen: the field past the end
  is not available, so the decoder states nothing that the wire did
  not, and the AIS floors already follow traffic. gpsd, the Rust `nmea`
  crate, pynmea2, libnmea and the GGA hook of Signal K take the
  sentence of the Saab, by their source. The case for 14 is that the
  standard defines no shorter GGA and that the capture loses no
  position by it.
- **12 fields**, the sentence through its last defined field, which
  gpsd takes, by its source. The GGA that gpsd's document on NMEA gives
  as its example has 12:
  `$GNGGA,001043.00,4404.14036,N,12118.85961,W,1,12,0.98,1113.0,M,-21.3,M*47`.
  Not chosen: that checksum is also the one of the same sentence with
  its two empty fields, so it does not show a sender that wrote 12.
  The logs and samples of gpsd, Signal K, OpenRVDAS and
  freeboard-server have 10,906 GGA sentences whose checksum verifies:
  12 of them have 13 fields, the ones of the Saab, one has 11, in a
  log whose sentences are spliced into one another, and none has 12.
  Fewer than 12 would part a number from its defined field.
- **The two differential fields together or not at all**, as gpsd reads
  them, by its source. Not chosen: no text of the standard pairs them,
  and each has a meaning alone.
- **Work out which field a short sentence left out**, so that the RMC
  of the Saab gives its mode. Not chosen: it is a guess, and the same
  11 fields are a whole RMC of an older edition.
