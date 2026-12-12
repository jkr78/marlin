# Discarded partials are queued records

`AisReassembler` discards a partial for four causes: replacement, timeout,
eviction, and a fragment out of order. Until 0.4.0 it reported them three
ways. Replacement was silent, timeout and eviction both queued
`AisError::ReassemblyTimeout`, and a fragment out of order returned
`ReassemblyOutOfOrder` from `feed_fragment` with the partial's discard implied.
None gave a fragment count, so a caller could not reconcile sentences
received against sentences decoded, and one consumer kept its own
reassembler for that reason.

From 0.4.0 the result of `feed_fragment` speaks for the fed fragment only,
and every discarded partial is a record of its own: one
`AisError::ReassemblyDiscarded(DiscardedPartial)` queued for
`take_pending_error`, for all four causes, carrying the cause, the
fragments the partial held, and its channel and sequential id. This gives
the guarantee the reassembler states and tests: every fragment fed ends in
exactly one of a completed payload, an `Err` for that fragment, a discard
record's `fragments` count, or a partial still held, which
`held_fragments()` counts. The guarantee is stated for `AisReassembler`
only; `AisFragmentParser` forwards the records, but it takes bytes, and a
count of fragments cannot close over bytes that never framed as a sentence.

The alternative considered for the out-of-order case was one combined
error: `ReassemblyOutOfOrder` carrying the partial's count plus one for the
offending fragment, so that one bad sentence gives one result. It was
rejected because the same variant is returned when no partial is open on
the key, where there is nothing to count, so a caller would have to tell
the two apart by a count of one; and because the record would then have two
shapes and two delivery paths, one for this cause and one for the other
three. The cost accepted is that one out-of-order sentence on an open
partial yields two results through `next_message`: the fragment's error,
then the partial's record.

There is no Cargo feature to turn the records off. Features unify across a
dependency graph, so one crate enabling it would change which errors another
crate's parser returns. The cost is one small `Copy` struct pushed onto a
queue that already existed, on the discard path only; the single-fragment
and completed-message paths are unchanged, and a test pins the size of
`AisError`.

Consequences: `ReassemblyTimeout` is removed; a replacement, silent before,
is now an error on the queue, and a caller that stops at the first error
stops there; a caller driving `AisReassembler` directly must drain
`take_pending_error`, or the queue grows by up to one record per fragment
fed. `DiscardedPartial` and `DiscardCause` are `#[non_exhaustive]`, so the
declared fragment count or the own-ship flag can be added to the record
later without a break.
