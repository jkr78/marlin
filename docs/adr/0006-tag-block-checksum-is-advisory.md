# TAG block checksum is advisory

An NMEA 4.10 TAG block carries its own `*hh` checksum. The envelope does
not enforce it: a sentence whose TAG block checksum mismatches is accepted,
and the mismatch is reported on the sentence as `TagBlock::checksum_ok`
and as a `tracing` debug event when that feature is enabled. The
sentence's own checksum is the authoritative integrity check; TAG block
encoders in the wild are sometimes buggy, and discarding otherwise valid
navigation data over a metadata checksum would lose real positions. Rejecting on mismatch was the alternative and was turned down
for that reason.

Until 0.4.0 the mismatch was reported only as the `tracing` event, and
with the feature off the checksum was not computed at all; a caller
could not re-check it, because the parsed sentence carried the TAG
content without its `*hh`. `TagBlock::checksum_ok` gives a strict caller
the status, so rejecting on mismatch is its choice and not the
envelope's.
