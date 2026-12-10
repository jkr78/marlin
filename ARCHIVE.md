# Marlin — closed TODO cards

Cards closed in `TODO.md` move here in the commit that closes them,
newest on top.

- [x] Keep the TAG block of a sentence that follows a cut one **CANCELLED 2026-12-10** no capture shows the input
  In `Streaming`, an unclosed TAG block directly followed by a tagged
  sentence with no line end between them yields two `MalformedTagBlock`
  and the sentence with `tag_block: None`: the second backslash is taken
  as the close of the first block. Resuming at the closing backslash
  after an orphaned TAG block would give one error and keep the TAG
  block, but a genuine orphaned TAG block would then yield two errors.
  Reopen if a capture or an ais-ingest report shows TAG blocks cut with
  no line end before the next tagged sentence. Found in the review of the
  Streaming resync rule. [envelope][draft]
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
  Streaming resync rule. [envelope][draft]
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
