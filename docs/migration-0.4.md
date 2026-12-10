# Migrating to 0.4.0

0.4.0 changes how `marlin-ais` reports a partial the reassembler
discards. Every discard is now one record,
`AisError::ReassemblyDiscarded(DiscardedPartial)`, and
`AisError::ReassemblyTimeout` is removed (ADR-0011). The terms used below
are the "Discard", "Replacement", "Timeout" and "Eviction" entries of
[`GLOSSARY.md`](../GLOSSARY.md).

```rust
#[non_exhaustive]
pub struct DiscardedPartial {
    pub cause: DiscardCause,
    pub fragments: u8,        // fragments the partial held
    pub channel: Option<u8>,  // as AivdmHeader::channel
    pub sequential_id: u8,
}

#[non_exhaustive]
pub enum DiscardCause { Replaced, TimedOut, Evicted, OutOfOrder }
```

## A match on `ReassemblyTimeout`

`ReassemblyTimeout` was queued for a timeout and for an eviction alike.
Match the record and read its cause:

```rust
// 0.3
Err(AisError::ReassemblyTimeout) => metrics.timeouts += 1,

// 0.4
Err(AisError::ReassemblyDiscarded(d)) => match d.cause {
    DiscardCause::TimedOut => metrics.timeouts += 1,
    DiscardCause::Evicted => metrics.evictions += 1,
    _ => metrics.other_discards += 1,
},
```

Both types are `#[non_exhaustive]`: the `match` needs a wildcard arm, and
the struct is read by field, never built or destructured in full.

## Two results that are new

| Input                                        | 0.3                         | 0.4                                                  |
| -------------------------------------------- | --------------------------- | ---------------------------------------------------- |
| Fragment 1 on a key with a partial open      | nothing                     | a `Replaced` record                                  |
| Fragment out of order on an open partial     | `ReassemblyOutOfOrder`      | `ReassemblyOutOfOrder`, then an `OutOfOrder` record  |
| Continuation with no partial on its key      | `ReassemblyOutOfOrder`      | unchanged                                            |
| Fragment 1 with every slot full              | `ReassemblyTimeout`         | an `Evicted` record                                  |
| `tick` past the age limit                    | `ReassemblyTimeout`         | a `TimedOut` record per partial                      |

A loop that stops at the first `Err` from `next_message` now stops on a
replacement. A loop that counts errors as sentences not decoded counts
`d.fragments` for a record and one for every other error.

## Accounting for every fragment

`ReassemblyOutOfOrder` and every other `Err` from
`AisReassembler::feed_fragment` speak for the fed fragment only. A record
counts the fragments the partial held and never the fragment that caused
the discard. So, on `AisReassembler`:

fragments fed = completed + errored + discarded + held

`AisReassembler::held_fragments()` reads the last term.
`AisReassembler::in_flight()` is renamed `held_partials()`; the value is
the same.

A caller that drives `AisReassembler` directly must drain
`take_pending_error` after each `feed_fragment` and each `tick`; the queue
grows by up to one record per fragment fed until it is drained.
`AisFragmentParser::next_message` drains it for you.

## Python

`marlin.ais.ReassemblyError` is raised once per discarded partial, with
the cause and the fragment count in its message; it has no new
attributes. A replaced partial raises where it was silent, so
`iter(strict=True)` stops on it, and a fragment out of order on an open
partial raises twice.
