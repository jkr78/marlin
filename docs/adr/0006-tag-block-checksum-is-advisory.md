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
the TAG blocks it is given. Every TAG block of the TAG block run before
a sentence is judged and carries its own `checksum_ok`, and
`TagBlocks::checksums_ok` says whether all of them matched: a caller
that drops a sentence for which it is `false` follows the line rule of
section 7.5. A lone TAG block run is yielded by `next_line` and
`parse_line` with the same status. A source yields each line of a
group and links none of them. `TagBlockGroupAssembler` links them for
a caller that feeds it the lines, and keeps this decision for a group:
the group is yielded, and `TagBlockGroup::checksums_ok` says whether
every TAG block of every line matched, so a caller that drops a group
for which it is `false` follows the group rule of section 7.5
(ADR-0019). `AisFragmentParser::next_tagged_message` in `marlin-ais`
passes the status on the same way: a `TaggedAisMessage` gives the TAG
blocks of its lines, and their `checksums_ok` (ADR-0022). Its
`next_message` and the parser of `marlin-nmea-0183` do not pass the
status on with a decoded message; only `Nmea0183Message::Unknown`
carries the `RawSentence`, and with it the TAG blocks.

The decision was revisited when the sources gained a checksum policy
(ADR-0023), and it stands. That policy governs the checksum of the
sentence alone: a source rejects no sentence over the checksum of a
TAG block, whatever its policy. The status above already gives every
caller of the envelope the choice, and a policy that rejected by
default would lose the positions this ADR keeps. A caller of the two
typed pulls that do not pass the status on still has none there.

Until 0.4.0 the mismatch was reported only as the `tracing` event, and
with the feature off the checksum was not computed at all; a caller
could not re-check it, because the parsed sentence carried the TAG
content without its `*hh`, and only that of the last TAG block before
the sentence. `TagBlock::checksum_ok` gives a strict caller the status,
so rejecting on mismatch is its choice and not the envelope's.
