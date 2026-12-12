# TAG block checksum is advisory

An NMEA 4.10 TAG block carries its own `*hh` checksum. The envelope does
not enforce it: a sentence whose TAG block checksum mismatches is accepted,
and the mismatch is reported on the sentence as `TagBlock::checksum_ok`
and as a `tracing` debug event when that feature is enabled. The
sentence's own checksum is the authoritative integrity check; TAG block
encoders in the wild are sometimes buggy, and discarding otherwise valid
navigation data over a metadata checksum would lose real positions.
Rejecting on mismatch was the alternative and was turned down for that
reason.

This departs from the standard. NMEA 0183 4.10 (section 7.5) rules that
a sentence is in error and should not be used when the checksum of any
TAG block before it fails, and that an error in one member of a `g:`
group voids the whole group.

A caller that pulls `RawSentence` from the envelope can be strict about
the TAG block it is given: it drops a sentence whose `checksum_ok` is
`false`. The status covers that one TAG block. When several TAG blocks
precede a sentence, only the last one's checksum is judged. A TAG block
with no sentence after it is skipped unjudged, so the group rule cannot
be followed. And the typed parsers of `marlin-ais` and
`marlin-nmea-0183` do not pass the status on with a decoded message;
only `Nmea0183Message::Unknown` carries the `RawSentence`, and with it
the TAG block.

The decision stands until `Parser` has a checksum policy that gives
every caller the choice; this ADR is revisited then.

Until 0.4.0 the mismatch was reported only as the `tracing` event, and
with the feature off the checksum was not computed at all; a caller
could not re-check it, because the parsed sentence carried the TAG
content without its `*hh`. `TagBlock::checksum_ok` gives a strict caller
the status, so rejecting on mismatch is its choice and not the
envelope's.
