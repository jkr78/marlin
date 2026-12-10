# Marlin — closed TODO cards

Cards closed in `TODO.md` move here in the commit that closes them,
newest on top.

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
