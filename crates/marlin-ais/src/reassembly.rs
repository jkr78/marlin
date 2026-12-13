//! Multi-sentence AIS reassembly.
//!
//! AIVDM/AIVDO encapsulates one AIS message into one or more NMEA 0183
//! sentences — the AIS payload is armored into 6-bit ASCII and split
//! when it exceeds the NMEA sentence-length ceiling. Downstream
//! decoders need the complete armored payload; this module reassembles
//! it from the fragments.
//!
//! # Design choices
//!
//! - **Reassembly key: `(channel, sequential_id)`.** This
//!   lets two multi-sentence messages interleave cleanly on different
//!   channels or different sequential IDs.
//!
//! - **A TAG block group replaces that key when it is valid.** Two
//!   stations on one merged feed often reuse a channel and a sequential
//!   id. A fragment whose TAG block carries a `g:` group that agrees
//!   with the AIVDM header is keyed on the group id and the source
//!   (`s:`) instead, through
//!   [`feed_fragment_tagged`](AisReassembler::feed_fragment_tagged).
//!   Any other fragment keeps the header key. The ordering rule, the
//!   slot limit, the timeout and the discard records are the same for
//!   both keys.
//!
//! - **Single-fragment fast path**: when `fragment_count == 1`, the
//!   reassembler returns a [`ReassembledPayload`] immediately without
//!   touching internal state. No allocation beyond the one `Vec<u8>`
//!   that owns the payload copy.
//!
//! - **Strict fragment ordering**: fragments must arrive in order
//!   1, 2, 3, ... . Any out-of-order arrival yields
//!   [`AisError::ReassemblyOutOfOrder`] and discards the partial.
//!
//! - **Eviction for memory safety**: this crate is sans-I/O and
//!   `#![no_std]`, so it cannot bound memory with a wall clock. The
//!   reassembler caps the number of concurrent partials instead: a
//!   first fragment that arrives with every slot full discards the
//!   oldest partial.
//!
//! - **Timeout is opt-in on top of it**:
//!   [`AisReassembler::with_timeout_ms`] sets an age limit, and the
//!   caller supplies the clock through [`tick`](AisReassembler::tick)
//!   (ADR-0004). The reassembler keeps the last ticked time and
//!   stamps each fragment with it; it never reads a clock itself.
//!
//! - **Every discard is a queued record**: the result of
//!   [`feed_fragment`](AisReassembler::feed_fragment) speaks for the
//!   fed fragment only. A partial discarded for any cause queues one
//!   [`DiscardedPartial`] for
//!   [`take_pending_error`](AisReassembler::take_pending_error), with
//!   the cause and the fragments the partial held (ADR-0011).

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::fmt;

use marlin_nmea_envelope::{OwnedTagBlock, TagBlock};

use crate::{AisError, AivdmHeader};

/// Default maximum number of concurrent multi-sentence assemblies held
/// by a reassembler. Sized for typical AIS receiver loads — real-world
/// channels rarely see more than a handful of partials at once.
pub const DEFAULT_MAX_PARTIALS: usize = 16;

/// The output of [`AisReassembler::feed_fragment`] when a complete
/// armored payload is ready for [`crate::armor::decode`].
///
/// `payload` is the **armored** byte slice (ASCII-6-bit), concatenated
/// across fragments. `fill_bits` is the final fragment's fill count,
/// which applies to the whole concatenated stream (intermediate
/// fragments conventionally carry `fill_bits = 0`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReassembledPayload {
    /// Concatenated armored payload bytes.
    pub payload: Vec<u8>,
    /// Fill bits to strip from the end of the decoded bit stream
    /// (taken from the last fragment; 0..=5).
    pub fill_bits: u8,
    /// `is_own_ship` propagated from the first fragment.
    pub is_own_ship: bool,
    /// The TAG block of the first fragment, if it had one.
    pub tag_block: Option<OwnedTagBlock>,
}

/// A partial the reassembler discarded before it completed.
///
/// One record is queued per discard, for every [`DiscardCause`], and
/// comes back from
/// [`take_pending_error`](AisReassembler::take_pending_error) inside
/// [`AisError::ReassemblyDiscarded`]. With the records a caller can
/// account for every fragment it fed; see [`AisReassembler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct DiscardedPartial {
    /// Why the partial was discarded.
    pub cause: DiscardCause,
    /// How many fragments the partial held when it was discarded. A
    /// fragment that was out of order is not among them: it has its own
    /// [`AisError::ReassemblyOutOfOrder`].
    pub fragments: u8,
    /// The partial's channel, as
    /// [`AivdmHeader::channel`](crate::AivdmHeader::channel).
    pub channel: Option<u8>,
    /// The partial's sequential id.
    pub sequential_id: u8,
}

impl fmt::Display for DiscardedPartial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, fragments held: {}", self.cause, self.fragments)
    }
}

/// Why the reassembler discarded a partial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DiscardCause {
    /// Replacement: a new first fragment arrived on the partial's
    /// channel and sequential id.
    Replaced,
    /// Timeout: the partial waited longer than the age limit for its
    /// next fragment.
    TimedOut,
    /// Eviction: the partial was the oldest when a new one opened with
    /// every slot full.
    Evicted,
    /// A fragment arrived on the partial's channel and sequential id
    /// with a fragment number or a fragment count the partial did not
    /// expect.
    OutOfOrder,
}

impl fmt::Display for DiscardCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Replaced => "replaced",
            Self::TimedOut => "timed out",
            Self::Evicted => "evicted",
            Self::OutOfOrder => "out of order",
        })
    }
}

/// Multi-sentence reassembler.
///
/// Feed it [`AivdmHeader`] values in the order they arrive; it buffers
/// multi-fragment messages and returns a [`ReassembledPayload`] when a
/// complete armored payload is available. Single-fragment messages are
/// returned immediately on the first call.
///
/// # Errors
///
/// [`feed_fragment`](Self::feed_fragment) can surface:
///
/// - [`AisError::MalformedWrapper`] — a multi-fragment header missing
///   `sequential_id`, or `fragment_number == 0`, or
///   `fragment_number > fragment_count`.
/// - [`AisError::ReassemblyOutOfOrder`] — fragment arrived with a
///   number other than the next expected one for its key, or no
///   partial is open on its `(channel, sequential_id)` key.
///
/// That result speaks for the fed fragment only. A discarded partial is
/// reported apart from it: each discard queues one
/// [`AisError::ReassemblyDiscarded`] for
/// [`take_pending_error`](Self::take_pending_error), whatever the
/// [`DiscardCause`]. A fragment that is out of order on an open partial
/// therefore gives two results: its own error, then the partial's
/// record.
///
/// # Accounting for every fragment
///
/// Every fragment fed ends in exactly one of four places:
///
/// 1. a completed payload,
/// 2. an `Err` returned for that fragment,
/// 3. the [`fragments`](DiscardedPartial::fragments) count of a discard
///    record,
/// 4. a partial still held.
///
/// So fragments fed = completed + errored + discarded + held, and
/// [`held_fragments`](Self::held_fragments) reads the last term.
#[derive(Debug)]
pub struct AisReassembler {
    partials: Vec<PartialMessage>,
    max_partials: usize,
    /// Caller-supplied age limit in monotonic milliseconds. `None`
    /// means no partial times out; only eviction applies.
    timeout_ms: Option<u64>,
    /// The clock as of the last [`tick`](AisReassembler::tick), in
    /// monotonic milliseconds. `None` until the first tick; partials
    /// opened before then carry no stamp.
    now_ms: Option<u64>,
    /// Discard records waiting for
    /// [`take_pending_error`](AisReassembler::take_pending_error),
    /// oldest first, one per discarded partial.
    pending_discards: VecDeque<DiscardedPartial>,
}

/// The key of a partial opened from a valid TAG block group.
#[derive(Debug)]
struct GroupKey {
    id: u32,
    /// The `s:` of the first fragment that had one. NMEA 4.10 puts `s:`
    /// on the first sentence only, so a later fragment may lack it.
    source: Option<Vec<u8>>,
}

#[derive(Debug)]
struct PartialMessage {
    /// `Some` when the partial is keyed on a TAG block group, `None`
    /// when it is keyed on `(channel, sequential_id)`.
    group: Option<GroupKey>,
    tag_block: Option<OwnedTagBlock>,
    channel: Option<u8>,
    sequential_id: u8,
    fragment_count: u8,
    /// 1-based number of the next fragment we expect to see.
    next_expected: u8,
    is_own_ship: bool,
    payload: Vec<u8>,
    /// Last-seen `fill_bits` — overwritten on each append; the final
    /// fragment's value is the one we use at completion.
    last_fill_bits: u8,
    /// The reassembler's clock when the last fragment was seen.
    /// `None` means the partial was opened before the first
    /// [`tick`](AisReassembler::tick) and never times out; eviction
    /// still applies.
    last_touched_ms: Option<u64>,
}

impl PartialMessage {
    /// Whether this partial belongs to the `(channel, sequential_id)`
    /// reassembly key. Every lookup goes through here so the two
    /// channels can never alias each other's sequential-id space.
    fn has_key(&self, channel: Option<u8>, sequential_id: u8) -> bool {
        self.group.is_none() && self.channel == channel && self.sequential_id == sequential_id
    }

    /// Whether this partial is in the TAG block group `id`. A source
    /// that is missing on either side matches, so a fragment without `s:`
    /// joins the group its first fragment opened.
    fn in_group(&self, id: u32, source: Option<&[u8]>) -> bool {
        self.group.as_ref().is_some_and(|key| {
            key.id == id
                && match (key.source.as_deref(), source) {
                    (Some(own), Some(other)) => own == other,
                    _ => true,
                }
        })
    }

    /// How many fragments this partial holds: `next_expected` is one
    /// past them.
    fn fragments_held(&self) -> u8 {
        self.next_expected.saturating_sub(1)
    }

    /// The discard record for this partial.
    fn discard_record(&self, cause: DiscardCause) -> DiscardedPartial {
        DiscardedPartial {
            cause,
            fragments: self.fragments_held(),
            channel: self.channel,
            sequential_id: self.sequential_id,
        }
    }
}

impl Default for AisReassembler {
    fn default() -> Self {
        Self::new()
    }
}

impl AisReassembler {
    /// Construct a reassembler with [`DEFAULT_MAX_PARTIALS`] slots.
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_partials(DEFAULT_MAX_PARTIALS)
    }

    /// Construct a reassembler with a caller-specified maximum number
    /// of concurrent partials. `max_partials` must be at least 1; a
    /// value of 0 is treated as 1 to keep the reassembler functional.
    #[must_use]
    pub fn with_max_partials(max_partials: usize) -> Self {
        Self {
            partials: Vec::new(),
            max_partials: max_partials.max(1),
            timeout_ms: None,
            now_ms: None,
            pending_discards: VecDeque::new(),
        }
    }

    /// Construct a reassembler with both eviction and a timeout: a
    /// partial older than `timeout_ms` is discarded. Callers advance
    /// the clock with
    /// [`tick`](Self::tick) before feeding fragments.
    ///
    /// 60 000 ms (60 s) is a typical value. The
    /// library itself never calls a clock — time is the caller's
    /// responsibility, which keeps the crate `#![no_std]` and
    /// sans-I/O.
    #[must_use]
    pub fn with_timeout_ms(max_partials: usize, timeout_ms: u64) -> Self {
        Self {
            partials: Vec::new(),
            max_partials: max_partials.max(1),
            timeout_ms: Some(timeout_ms),
            now_ms: None,
            pending_discards: VecDeque::new(),
        }
    }

    /// Maximum number of partials this reassembler holds before it
    /// evicts the oldest.
    #[must_use]
    pub fn max_partials(&self) -> usize {
        self.max_partials
    }

    /// The age limit past which a partial times out, in monotonic
    /// milliseconds. `None` means no timeout.
    #[must_use]
    pub fn timeout_ms(&self) -> Option<u64> {
        self.timeout_ms
    }

    /// Replace the age limit. Pass `None` for no timeout; stamped
    /// partials keep their stamps, but no tick discards them until a
    /// new limit is set.
    pub fn set_timeout_ms(&mut self, timeout_ms: Option<u64>) {
        self.timeout_ms = timeout_ms;
    }

    /// Number of partials currently held.
    #[must_use]
    pub fn held_partials(&self) -> usize {
        self.partials.len()
    }

    /// Number of fragments in the partials currently held: the "held"
    /// term of the accounting on [`AisReassembler`].
    #[must_use]
    pub fn held_fragments(&self) -> usize {
        self.partials
            .iter()
            .map(|p| usize::from(p.fragments_held()))
            .sum()
    }

    /// Pop the oldest queued discard record, an
    /// [`AisError::ReassemblyDiscarded`]. The parser wrapper calls this
    /// between fragments so discards surface in order.
    pub fn take_pending_error(&mut self) -> Option<AisError> {
        self.pending_discards
            .pop_front()
            .map(AisError::ReassemblyDiscarded)
    }

    /// Feed an AIVDM/AIVDO header into the reassembler.
    ///
    /// The partial it opens or appends to is stamped with the clock
    /// as of the last [`tick`](Self::tick). Before the first tick
    /// there is no stamp, and such a partial never times out.
    ///
    /// A caller driving the reassembler directly must drain
    /// [`take_pending_error`](Self::take_pending_error): a fed fragment
    /// can discard a partial, and the queue grows by up to one record
    /// per fragment fed until it is drained.
    ///
    /// Returns:
    /// - `Ok(Some(payload))` — a complete armored payload is ready.
    /// - `Ok(None)` — fragment accepted; still waiting for more.
    /// - `Err(..)` — the fragment is malformed or violates the
    ///   reassembly contract; no complete payload was emitted.
    pub fn feed_fragment(
        &mut self,
        header: &AivdmHeader<'_>,
    ) -> Result<Option<ReassembledPayload>, AisError> {
        self.feed_fragment_tagged(header, None)
    }

    /// Feed an AIVDM/AIVDO header with the TAG block of its sentence.
    ///
    /// With `None`, this is [`feed_fragment`](Self::feed_fragment). With
    /// a TAG block whose `g:` group is valid, the fragment is keyed on
    /// the group id and the source instead of `(channel,
    /// sequential_id)`. A group is valid when its part and total equal
    /// the header's fragment number and fragment count; any other
    /// group, or none, falls back to the header key.
    ///
    /// # Errors
    ///
    /// As [`feed_fragment`](Self::feed_fragment).
    pub fn feed_fragment_tagged(
        &mut self,
        header: &AivdmHeader<'_>,
        tag_block: Option<&TagBlock<'_>>,
    ) -> Result<Option<ReassembledPayload>, AisError> {
        // Validate the fragment-numbering invariants first — these
        // checks apply to single and multi-fragment messages alike.
        if header.fragment_count == 0
            || header.fragment_number == 0
            || header.fragment_number > header.fragment_count
        {
            return Err(AisError::MalformedWrapper);
        }

        // Fast path: a self-contained single-fragment message.
        if header.fragment_count == 1 {
            return Ok(Some(ReassembledPayload {
                payload: header.payload.to_vec(),
                fill_bits: header.fill_bits,
                is_own_ship: header.is_own_ship,
                tag_block: tag_block.map(|tag| OwnedTagBlock::from(*tag)),
            }));
        }

        // Multi-fragment: sequential_id is required.
        let seq_id = header.sequential_id.ok_or(AisError::MalformedWrapper)?;
        let group = tag_block.and_then(|tag| Self::valid_group(header, tag));

        if header.fragment_number == 1 {
            self.open_partial(header, seq_id, tag_block, group);
            return Ok(None);
        }

        self.append_to_partial(header, seq_id, group)
    }

    /// The group id and source of a TAG block whose `g:` agrees with the
    /// header.
    fn valid_group<'t>(
        header: &AivdmHeader<'_>,
        tag_block: &TagBlock<'t>,
    ) -> Option<(u32, Option<&'t [u8]>)> {
        let group = tag_block.group()?;
        (group.part == u32::from(header.fragment_number)
            && group.total == u32::from(header.fragment_count))
        .then(|| (group.id, tag_block.source()))
    }

    /// Advance the clock to `now_ms` and discard any partial whose
    /// last-touched stamp is older than
    /// [`timeout_ms`](Self::timeout_ms). Each one queues a
    /// [`DiscardCause::TimedOut`] record for
    /// [`take_pending_error`](Self::take_pending_error). Fragments
    /// fed after this call are stamped with `now_ms`.
    ///
    /// Partials opened before the first tick have no stamp and are
    /// immune. Nothing times out when `timeout_ms` is `None`; the
    /// clock still advances.
    pub fn tick(&mut self, now_ms: u64) {
        self.now_ms = Some(now_ms);
        let Some(timeout) = self.timeout_ms else {
            return;
        };
        let pending_discards = &mut self.pending_discards;
        self.partials.retain(|p| {
            let timed_out = p
                .last_touched_ms
                .is_some_and(|t| now_ms.saturating_sub(t) > timeout);
            if timed_out {
                pending_discards.push_back(p.discard_record(DiscardCause::TimedOut));
            }
            !timed_out
        });
    }

    /// Open a partial for a first fragment, replacing one already open
    /// on its key.
    fn open_partial(
        &mut self,
        header: &AivdmHeader<'_>,
        seq_id: u8,
        tag_block: Option<&TagBlock<'_>>,
        group: Option<(u32, Option<&[u8]>)>,
    ) {
        // Replacement: a partial already open on the key was cut short
        // by this fragment 1, as when a transmitter truncates a
        // multi-sentence message and starts the next one at once.
        let pending_discards = &mut self.pending_discards;
        self.partials.retain(|p| {
            let replaced = match group {
                Some((id, source)) => p.in_group(id, source),
                None => p.has_key(header.channel, seq_id),
            };
            if replaced {
                pending_discards.push_back(p.discard_record(DiscardCause::Replaced));
            }
            !replaced
        });

        // Eviction: with every slot full, the oldest partial goes
        // (index 0 is the longest-standing; len >= max_partials >= 1).
        if self.partials.len() >= self.max_partials {
            let evicted = self.partials.remove(0);
            self.pending_discards
                .push_back(evicted.discard_record(DiscardCause::Evicted));
        }

        self.partials.push(PartialMessage {
            group: group.map(|(id, source)| GroupKey {
                id,
                source: source.map(<[u8]>::to_vec),
            }),
            tag_block: tag_block.map(|tag| OwnedTagBlock::from(*tag)),
            channel: header.channel,
            sequential_id: seq_id,
            fragment_count: header.fragment_count,
            next_expected: 2,
            is_own_ship: header.is_own_ship,
            payload: header.payload.to_vec(),
            last_fill_bits: header.fill_bits,
            last_touched_ms: self.now_ms,
        });
    }

    /// The partial a fragment 2 or later belongs to. On the group key
    /// the oldest partial of the group that waits for this fragment is
    /// the one; if none waits for it, the oldest of the group, which the
    /// fragment then breaks.
    fn find_partial(
        &self,
        header: &AivdmHeader<'_>,
        seq_id: u8,
        group: Option<(u32, Option<&[u8]>)>,
    ) -> Option<usize> {
        let Some((id, source)) = group else {
            return self
                .partials
                .iter()
                .position(|p| p.has_key(header.channel, seq_id));
        };
        self.partials
            .iter()
            .position(|p| {
                p.in_group(id, source)
                    && p.fragment_count == header.fragment_count
                    && p.next_expected == header.fragment_number
            })
            .or_else(|| self.partials.iter().position(|p| p.in_group(id, source)))
    }

    /// Append to an existing partial. `fragment_number` is guaranteed
    /// to be >= 2 at this point.
    fn append_to_partial(
        &mut self,
        header: &AivdmHeader<'_>,
        seq_id: u8,
        group: Option<(u32, Option<&[u8]>)>,
    ) -> Result<Option<ReassembledPayload>, AisError> {
        // Channels A and B carry independent sequential-id spaces, so
        // a partial on the other channel is simply not ours; a
        // fragment with no partial on its own key is out of order.
        let Some(idx) = self.find_partial(header, seq_id, group) else {
            return Err(AisError::ReassemblyOutOfOrder);
        };

        // Validate against the partial through an immutable borrow so
        // we stay clear of `clippy::indexing-slicing`.
        let Some(partial) = self.partials.get(idx) else {
            return Err(AisError::ReassemblyOutOfOrder);
        };
        if partial.fragment_count != header.fragment_count
            || partial.next_expected != header.fragment_number
        {
            // The error speaks for the fed fragment; the partial it
            // broke gets its own record.
            let broken = self.partials.remove(idx);
            self.pending_discards
                .push_back(broken.discard_record(DiscardCause::OutOfOrder));
            return Err(AisError::ReassemblyOutOfOrder);
        }

        // Append via a scoped mutable borrow; the borrow ends before
        // we touch `self.partials` again to remove on completion.
        let is_complete = {
            let Some(partial) = self.partials.get_mut(idx) else {
                return Err(AisError::ReassemblyOutOfOrder);
            };
            partial.payload.extend_from_slice(header.payload);
            partial.next_expected = partial.next_expected.saturating_add(1);
            partial.last_fill_bits = header.fill_bits;
            // Refresh the age stamp. A partial opened before the first
            // tick picks up a stamp on its first append after one.
            partial.last_touched_ms = self.now_ms;
            if let (Some(key), Some((_, Some(source)))) = (partial.group.as_mut(), group) {
                key.source.get_or_insert_with(|| source.to_vec());
            }
            header.fragment_number == partial.fragment_count
        };

        if is_complete {
            let complete = self.partials.remove(idx);
            return Ok(Some(ReassembledPayload {
                payload: complete.payload,
                fill_bits: complete.last_fill_bits,
                is_own_ship: complete.is_own_ship,
                tag_block: complete.tag_block,
            }));
        }

        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn header(
        frag_count: u8,
        frag_num: u8,
        seq_id: Option<u8>,
        channel: Option<u8>,
        payload: &[u8],
        fill_bits: u8,
    ) -> AivdmHeader<'_> {
        AivdmHeader {
            is_own_ship: false,
            fragment_count: frag_count,
            fragment_number: frag_num,
            sequential_id: seq_id,
            channel,
            payload,
            fill_bits,
        }
    }

    fn discarded(cause: DiscardCause, fragments: u8, channel: u8, sequential_id: u8) -> AisError {
        AisError::ReassemblyDiscarded(DiscardedPartial {
            cause,
            fragments,
            channel: Some(channel),
            sequential_id,
        })
    }

    // -----------------------------------------------------------------
    // Single-fragment fast path
    // -----------------------------------------------------------------

    #[test]
    fn single_fragment_returns_immediately() {
        let mut r = AisReassembler::new();
        let h = header(1, 1, None, Some(b'A'), b"HELLO", 2);
        let out = r.feed_fragment(&h).unwrap().unwrap();
        assert_eq!(out.payload, b"HELLO");
        assert_eq!(out.fill_bits, 2);
        assert_eq!(r.held_partials(), 0);
    }

    #[test]
    fn single_fragment_propagates_is_own_ship() {
        let mut r = AisReassembler::new();
        let mut h = header(1, 1, None, Some(b'A'), b"X", 0);
        h.is_own_ship = true;
        let out = r.feed_fragment(&h).unwrap().unwrap();
        assert!(out.is_own_ship);
    }

    // -----------------------------------------------------------------
    // Two-fragment in-order happy path
    // -----------------------------------------------------------------

    #[test]
    fn two_fragments_in_order_complete() {
        let mut r = AisReassembler::new();
        assert!(r
            .feed_fragment(&header(2, 1, Some(3), Some(b'A'), b"AAA", 0))
            .unwrap()
            .is_none());
        assert_eq!(r.held_partials(), 1);
        let out = r
            .feed_fragment(&header(2, 2, Some(3), Some(b'A'), b"BBB", 2))
            .unwrap()
            .unwrap();
        assert_eq!(out.payload, b"AAABBB");
        assert_eq!(out.fill_bits, 2);
        assert_eq!(r.held_partials(), 0);
    }

    #[test]
    fn three_fragments_in_order_complete() {
        let mut r = AisReassembler::new();
        for (n, frag) in [(1u8, &b"AA"[..]), (2, &b"BB"[..])] {
            let h = header(3, n, Some(5), Some(b'A'), frag, 0);
            assert!(r.feed_fragment(&h).unwrap().is_none());
        }
        let out = r
            .feed_fragment(&header(3, 3, Some(5), Some(b'A'), b"CC", 4))
            .unwrap()
            .unwrap();
        assert_eq!(out.payload, b"AABBCC");
        assert_eq!(out.fill_bits, 4);
    }

    // -----------------------------------------------------------------
    // Out-of-order handling
    // -----------------------------------------------------------------

    #[test]
    fn out_of_order_yields_error_and_discards_partial() {
        let mut r = AisReassembler::new();
        for n in [1, 2] {
            assert!(r
                .feed_fragment(&header(4, n, Some(1), Some(b'B'), b"AAA", 0))
                .unwrap()
                .is_none());
        }
        // Skip fragment 3, jump to 4.
        match r.feed_fragment(&header(4, 4, Some(1), Some(b'B'), b"DDD", 0)) {
            Err(AisError::ReassemblyOutOfOrder) => {}
            other => panic!("expected ReassemblyOutOfOrder, got {other:?}"),
        }
        assert_eq!(r.held_partials(), 0);
        // The error speaks for fragment 4; the record counts the two
        // fragments the partial held.
        assert_eq!(
            r.take_pending_error(),
            Some(discarded(DiscardCause::OutOfOrder, 2, b'B', 1))
        );
        assert!(r.take_pending_error().is_none());
    }

    #[test]
    fn fragment_without_prior_first_is_out_of_order() {
        let mut r = AisReassembler::new();
        match r.feed_fragment(&header(2, 2, Some(9), Some(b'A'), b"X", 0)) {
            Err(AisError::ReassemblyOutOfOrder) => {}
            other => panic!("expected ReassemblyOutOfOrder, got {other:?}"),
        }
        // No partial was open on the key, so nothing was discarded.
        assert!(r.take_pending_error().is_none());
    }

    #[test]
    fn inconsistent_fragment_count_is_out_of_order() {
        let mut r = AisReassembler::new();
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"A", 0))
            .unwrap();
        match r.feed_fragment(&header(3, 2, Some(1), Some(b'A'), b"B", 0)) {
            Err(AisError::ReassemblyOutOfOrder) => {}
            other => panic!("expected ReassemblyOutOfOrder, got {other:?}"),
        }
        assert_eq!(r.held_partials(), 0);
        assert_eq!(
            r.take_pending_error(),
            Some(discarded(DiscardCause::OutOfOrder, 1, b'A', 1))
        );
    }

    // -----------------------------------------------------------------
    // Same sequential id on the other channel is a different key
    // -----------------------------------------------------------------

    #[test]
    fn fragment_on_other_channel_is_out_of_order_and_keeps_partial() {
        let mut r = AisReassembler::new();
        r.feed_fragment(&header(2, 1, Some(4), Some(b'A'), b"A", 0))
            .unwrap();
        // Fragment 2 on B has no partial on (B, 4) — it is stray.
        match r.feed_fragment(&header(2, 2, Some(4), Some(b'B'), b"B", 0)) {
            Err(AisError::ReassemblyOutOfOrder) => {}
            other => panic!("expected ReassemblyOutOfOrder, got {other:?}"),
        }
        // The partial on (A, 4) is untouched and still completes.
        assert_eq!(r.held_partials(), 1);
        let out = r
            .feed_fragment(&header(2, 2, Some(4), Some(b'A'), b"a", 0))
            .unwrap()
            .unwrap();
        assert_eq!(out.payload, b"Aa");
        assert_eq!(r.held_partials(), 0);
    }

    // -----------------------------------------------------------------
    // Interleaving on different sequential IDs
    // -----------------------------------------------------------------

    #[test]
    fn interleaved_messages_on_different_seq_ids_both_complete() {
        let mut r = AisReassembler::new();
        // Two partials open at once, fragments arriving
        // interleaved: (1,seq=3), (1,seq=5), (2,seq=3), (2,seq=5).
        assert!(r
            .feed_fragment(&header(2, 1, Some(3), Some(b'A'), b"A3a", 0))
            .unwrap()
            .is_none());
        assert!(r
            .feed_fragment(&header(2, 1, Some(5), Some(b'A'), b"A5a", 0))
            .unwrap()
            .is_none());
        assert_eq!(r.held_partials(), 2);
        let m3 = r
            .feed_fragment(&header(2, 2, Some(3), Some(b'A'), b"A3b", 0))
            .unwrap()
            .unwrap();
        assert_eq!(m3.payload, b"A3aA3b");
        let m5 = r
            .feed_fragment(&header(2, 2, Some(5), Some(b'A'), b"A5b", 0))
            .unwrap()
            .unwrap();
        assert_eq!(m5.payload, b"A5aA5b");
        assert_eq!(r.held_partials(), 0);
    }

    // -----------------------------------------------------------------
    // Same sequential id on different channels: treated as separate
    // partials (both complete independently).
    // -----------------------------------------------------------------

    #[test]
    fn interleaved_messages_on_different_channels_both_complete() {
        let mut r = AisReassembler::new();
        // First fragment on A.
        r.feed_fragment(&header(2, 1, Some(7), Some(b'A'), b"Aa", 0))
            .unwrap();
        // First fragment on B with same seq_id — legitimately independent.
        r.feed_fragment(&header(2, 1, Some(7), Some(b'B'), b"Ba", 0))
            .unwrap();
        assert_eq!(r.held_partials(), 2);
        let from_a = r
            .feed_fragment(&header(2, 2, Some(7), Some(b'A'), b"Ab", 0))
            .unwrap()
            .unwrap();
        let from_b = r
            .feed_fragment(&header(2, 2, Some(7), Some(b'B'), b"Bb", 0))
            .unwrap()
            .unwrap();
        assert_eq!(from_a.payload, b"AaAb");
        assert_eq!(from_b.payload, b"BaBb");
    }

    #[test]
    fn same_sequence_id_on_both_channels_completes_both() {
        // Regression: the second fragments arrive in the opposite order
        // to the first ones — (1,A), (1,B), (2,B), (2,A). A seq-id-only
        // lookup matched B's second fragment against A's partial, raised
        // a channel mismatch, and discarded both partials.
        let mut r = AisReassembler::new();
        assert!(r
            .feed_fragment(&header(2, 1, Some(7), Some(b'A'), b"Aa", 0))
            .unwrap()
            .is_none());
        assert!(r
            .feed_fragment(&header(2, 1, Some(7), Some(b'B'), b"Ba", 0))
            .unwrap()
            .is_none());
        assert_eq!(r.held_partials(), 2);
        let from_b = r
            .feed_fragment(&header(2, 2, Some(7), Some(b'B'), b"Bb", 0))
            .unwrap()
            .unwrap();
        assert_eq!(r.held_partials(), 1);
        let from_a = r
            .feed_fragment(&header(2, 2, Some(7), Some(b'A'), b"Ab", 0))
            .unwrap()
            .unwrap();
        assert_eq!(from_b.payload, b"BaBb");
        assert_eq!(from_a.payload, b"AaAb");
        assert_eq!(r.held_partials(), 0);
        assert!(r.take_pending_error().is_none());
    }

    // -----------------------------------------------------------------
    // Missing sequential_id on multi-fragment → MalformedWrapper
    // -----------------------------------------------------------------

    #[test]
    fn multi_fragment_without_seq_id_is_malformed() {
        let mut r = AisReassembler::new();
        match r.feed_fragment(&header(2, 1, None, Some(b'A'), b"X", 0)) {
            Err(AisError::MalformedWrapper) => {}
            other => panic!("expected MalformedWrapper, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Malformed fragment numbering
    // -----------------------------------------------------------------

    #[test]
    fn zero_fragment_count_is_malformed() {
        let mut r = AisReassembler::new();
        match r.feed_fragment(&header(0, 1, None, Some(b'A'), b"X", 0)) {
            Err(AisError::MalformedWrapper) => {}
            other => panic!("expected MalformedWrapper, got {other:?}"),
        }
    }

    #[test]
    fn zero_fragment_number_is_malformed() {
        let mut r = AisReassembler::new();
        match r.feed_fragment(&header(2, 0, Some(1), Some(b'A'), b"X", 0)) {
            Err(AisError::MalformedWrapper) => {}
            other => panic!("expected MalformedWrapper, got {other:?}"),
        }
    }

    #[test]
    fn fragment_number_beyond_count_is_malformed() {
        let mut r = AisReassembler::new();
        match r.feed_fragment(&header(2, 3, Some(1), Some(b'A'), b"X", 0)) {
            Err(AisError::MalformedWrapper) => {}
            other => panic!("expected MalformedWrapper, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // Eviction queues a record for the next error poll
    // -----------------------------------------------------------------

    #[test]
    fn full_slots_evict_the_oldest_partial_and_queue_a_record() {
        let mut r = AisReassembler::with_max_partials(2);
        // Fill the two slots: three fragments on (B, 1), one on (A, 2).
        for n in [1, 2, 3] {
            r.feed_fragment(&header(4, n, Some(1), Some(b'B'), b"a", 0))
                .unwrap();
        }
        r.feed_fragment(&header(2, 1, Some(2), Some(b'A'), b"b", 0))
            .unwrap();
        assert_eq!(r.held_partials(), 2);
        assert!(r.take_pending_error().is_none());

        // A third first fragment evicts the oldest partial, and is
        // itself accepted.
        let opening = r.feed_fragment(&header(2, 1, Some(3), Some(b'A'), b"c", 0));
        assert_eq!(opening, Ok(None));
        assert_eq!(r.held_partials(), 2);

        assert_eq!(
            r.take_pending_error(),
            Some(discarded(DiscardCause::Evicted, 3, b'B', 1))
        );
        assert!(r.take_pending_error().is_none());
    }

    // -----------------------------------------------------------------
    // Replacement: fragment 1 on an open key discards the partial there
    // (a transmitter that cut a multi-sentence message short starts the
    // next one on the same sequential id).
    // -----------------------------------------------------------------

    #[test]
    fn first_fragment_on_an_open_key_replaces_the_partial() {
        let mut r = AisReassembler::new();
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"old", 0))
            .unwrap();
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"new", 0))
            .unwrap();
        let out = r
            .feed_fragment(&header(2, 2, Some(1), Some(b'A'), b"tail", 0))
            .unwrap()
            .unwrap();
        assert_eq!(out.payload, b"newtail");
    }

    #[test]
    fn replacement_queues_a_record_with_the_fragments_held() {
        let mut r = AisReassembler::new();
        r.feed_fragment(&header(3, 1, Some(1), Some(b'A'), b"old", 0))
            .unwrap();
        r.feed_fragment(&header(3, 2, Some(1), Some(b'A'), b"old", 0))
            .unwrap();
        assert!(r.take_pending_error().is_none());

        let replacing = r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"new", 0));

        assert_eq!(replacing, Ok(None));
        assert_eq!(
            r.take_pending_error(),
            Some(discarded(DiscardCause::Replaced, 2, b'A', 1))
        );
        assert!(r.take_pending_error().is_none());
        assert_eq!(r.held_partials(), 1);
    }

    #[test]
    fn a_record_carries_an_absent_channel_as_none() {
        let mut r = AisReassembler::new();
        r.feed_fragment(&header(2, 1, Some(7), None, b"old", 0))
            .unwrap();
        r.feed_fragment(&header(2, 1, Some(7), None, b"new", 0))
            .unwrap();
        assert_eq!(
            r.take_pending_error(),
            Some(AisError::ReassemblyDiscarded(DiscardedPartial {
                cause: DiscardCause::Replaced,
                fragments: 1,
                channel: None,
                sequential_id: 7,
            }))
        );
    }

    // -----------------------------------------------------------------
    // with_max_partials(0) clamps to 1 — still functional
    // -----------------------------------------------------------------

    #[test]
    fn zero_max_partials_clamps_to_one() {
        let mut r = AisReassembler::with_max_partials(0);
        assert_eq!(r.max_partials(), 1);
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        assert_eq!(r.held_partials(), 1);
    }

    // -----------------------------------------------------------------
    // Clock-based timeout: tick, then feed
    // -----------------------------------------------------------------

    #[test]
    fn tick_past_the_age_limit_discards_the_partial() {
        let mut r = AisReassembler::with_timeout_ms(16, 60_000);
        r.tick(1_000);
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        assert_eq!(r.held_partials(), 1);

        // 60.001 s later — still within timeout window.
        r.tick(1_000 + 60_000);
        assert_eq!(r.held_partials(), 1);
        assert!(r.take_pending_error().is_none());

        // One ms past the age limit — the partial times out.
        r.tick(1_000 + 60_001);
        assert_eq!(r.held_partials(), 0);
        assert_eq!(
            r.take_pending_error(),
            Some(discarded(DiscardCause::TimedOut, 1, b'A', 1))
        );
        assert!(r.take_pending_error().is_none());
    }

    #[test]
    fn tick_past_the_age_limit_queues_one_record_per_partial() {
        let mut r = AisReassembler::with_timeout_ms(16, 1_000);
        r.tick(100);
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        r.tick(200);
        r.feed_fragment(&header(2, 1, Some(2), Some(b'A'), b"b", 0))
            .unwrap();
        r.tick(300);
        r.feed_fragment(&header(2, 1, Some(3), Some(b'A'), b"c", 0))
            .unwrap();
        assert_eq!(r.held_partials(), 3);

        // At t = 1500, all three are past their timeout (age > 1000).
        r.tick(1_500);
        assert_eq!(r.held_partials(), 0);
        // One record per partial, oldest first: the queue keeps the
        // count and does not collapse to one signal.
        for sequential_id in [1, 2, 3] {
            assert_eq!(
                r.take_pending_error(),
                Some(discarded(DiscardCause::TimedOut, 1, b'A', sequential_id))
            );
        }
        assert!(r.take_pending_error().is_none());
    }

    #[test]
    fn tick_without_timeout_set_is_noop() {
        let mut r = AisReassembler::new(); // no timeout
        r.tick(0);
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        r.tick(u64::MAX); // the end of time — still no timeout.
        assert_eq!(r.held_partials(), 1);
        assert!(r.take_pending_error().is_none());
    }

    #[test]
    fn partials_opened_before_the_first_tick_are_immune() {
        let mut r = AisReassembler::with_timeout_ms(16, 100);
        // No tick yet — no stamp.
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        r.tick(1_000_000);
        assert_eq!(r.held_partials(), 1);
        assert!(r.take_pending_error().is_none());
    }

    #[test]
    fn append_after_a_tick_stamps_a_partial_opened_before_it() {
        let mut r = AisReassembler::with_timeout_ms(16, 100);
        r.feed_fragment(&header(3, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        r.tick(1_000);
        r.feed_fragment(&header(3, 2, Some(1), Some(b'A'), b"b", 0))
            .unwrap();
        // Stamped at 1_000 on the append; 101 ms later it times out.
        r.tick(1_101);
        assert_eq!(r.held_partials(), 0);
        assert_eq!(
            r.take_pending_error(),
            Some(discarded(DiscardCause::TimedOut, 2, b'A', 1))
        );
    }

    #[test]
    fn append_refreshes_partial_timestamp() {
        // A multi-fragment message that arrives slowly: fragment 1 at
        // t=0, fragment 2 at t=500 (inside the 1000ms timeout). The
        // append must refresh the stamp so a later tick(t=1200)
        // computes age against 500, not 0.
        let mut r = AisReassembler::with_timeout_ms(16, 1_000);
        r.tick(0);
        r.feed_fragment(&header(3, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        r.tick(500);
        r.feed_fragment(&header(3, 2, Some(1), Some(b'A'), b"b", 0))
            .unwrap();

        // At t=1200 age-from-last-touch is 700 < 1000 — still alive.
        r.tick(1_200);
        assert_eq!(r.held_partials(), 1);
        assert!(r.take_pending_error().is_none());

        // Fragment 3 completes the message.
        r.tick(1_300);
        let out = r
            .feed_fragment(&header(3, 3, Some(1), Some(b'A'), b"c", 2))
            .unwrap()
            .unwrap();
        assert_eq!(out.payload, b"abc");
    }

    #[test]
    fn set_timeout_ms_sets_and_clears_the_age_limit() {
        let mut r = AisReassembler::new();
        assert_eq!(r.timeout_ms(), None);
        r.set_timeout_ms(Some(100));
        assert_eq!(r.timeout_ms(), Some(100));
        r.set_timeout_ms(None);
        assert_eq!(r.timeout_ms(), None);
    }

    #[test]
    fn eviction_queues_one_record_per_partial() {
        let mut r = AisReassembler::with_max_partials(1);
        // Three first fragments on different sequential ids: two evictions.
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"a", 0))
            .unwrap();
        r.feed_fragment(&header(2, 1, Some(2), Some(b'A'), b"b", 0))
            .unwrap();
        r.feed_fragment(&header(2, 1, Some(3), Some(b'A'), b"c", 0))
            .unwrap();
        for sequential_id in [1, 2] {
            assert_eq!(
                r.take_pending_error(),
                Some(discarded(DiscardCause::Evicted, 1, b'A', sequential_id))
            );
        }
        assert!(r.take_pending_error().is_none());
    }

    // -----------------------------------------------------------------
    // Every fragment fed is accounted for
    // -----------------------------------------------------------------

    #[test]
    fn held_fragments_counts_the_fragments_in_every_partial() {
        let mut r = AisReassembler::new();
        assert_eq!(r.held_fragments(), 0);
        // Three fragments on (A, 1) and one on (B, 2).
        for n in [1, 2, 3] {
            r.feed_fragment(&header(4, n, Some(1), Some(b'A'), b"a", 0))
                .unwrap();
        }
        r.feed_fragment(&header(2, 1, Some(2), Some(b'B'), b"b", 0))
            .unwrap();
        assert_eq!(r.held_partials(), 2);
        assert_eq!(r.held_fragments(), 4);

        // Completing (B, 2) leaves the three on (A, 1).
        r.feed_fragment(&header(2, 2, Some(2), Some(b'B'), b"b", 0))
            .unwrap();
        assert_eq!(r.held_fragments(), 3);
    }

    #[test]
    fn every_fragment_fed_is_completed_errored_discarded_or_held() {
        let mut r = AisReassembler::with_timeout_ms(2, 1_000);
        let mut fed = 0_u32;
        let mut completed = 0_u32;
        let mut errored = 0_u32;
        let mut step = |r: &mut AisReassembler, count, number, seq_id, channel| {
            fed += 1;
            match r.feed_fragment(&header(count, number, seq_id, Some(channel), b"x", 0)) {
                Ok(Some(_)) => completed += u32::from(count),
                Ok(None) => {}
                Err(_) => errored += 1,
            }
        };

        r.tick(0);
        // A single-fragment message completes at once.
        step(&mut r, 1, 1, None, b'A');
        // Two fragments on (A, 1), replaced, and the new message completes.
        step(&mut r, 3, 1, Some(1), b'A');
        step(&mut r, 3, 2, Some(1), b'A');
        step(&mut r, 2, 1, Some(1), b'A');
        step(&mut r, 2, 2, Some(1), b'A');
        // A continuation with no partial, and a malformed header.
        step(&mut r, 2, 2, Some(9), b'A');
        step(&mut r, 0, 1, None, b'A');
        // One fragment on (B, 2), discarded by a fragment out of order.
        step(&mut r, 3, 1, Some(2), b'B');
        step(&mut r, 3, 3, Some(2), b'B');
        // (A, 3) holds one fragment and (A, 4) two; (B, 5) evicts (A, 3).
        step(&mut r, 2, 1, Some(3), b'A');
        step(&mut r, 4, 1, Some(4), b'A');
        step(&mut r, 4, 2, Some(4), b'A');
        step(&mut r, 2, 1, Some(5), b'B');
        // (A, 4) and (B, 5) time out.
        r.tick(2_000);
        // (A, 6) is still held, with two fragments.
        step(&mut r, 3, 1, Some(6), b'A');
        step(&mut r, 3, 2, Some(6), b'A');

        let mut discarded = 0_u32;
        while let Some(err) = r.take_pending_error() {
            match err {
                AisError::ReassemblyDiscarded(d) => discarded += u32::from(d.fragments),
                other => panic!("expected ReassemblyDiscarded, got {other:?}"),
            }
        }

        assert_eq!(r.held_partials(), 1);
        assert_eq!(r.held_fragments(), 2);
        assert_eq!((fed, completed, errored, discarded), (15, 3, 3, 7));
        assert_eq!(fed, completed + errored + discarded + 2);
    }

    // -----------------------------------------------------------------
    // TAG block groups
    // -----------------------------------------------------------------

    fn feed(
        r: &mut AisReassembler,
        h: &AivdmHeader<'_>,
        tag: &[u8],
    ) -> Result<Option<ReassembledPayload>, AisError> {
        r.feed_fragment_tagged(h, Some(&TagBlock::new(tag, true)))
    }

    #[test]
    fn stations_that_share_a_channel_and_a_sequential_id_stay_apart_by_group() {
        let a1 = header(2, 1, Some(1), Some(b'A'), b"AAAA", 0);
        let a2 = header(2, 2, Some(1), Some(b'A'), b"aaaa", 2);
        let b1 = header(2, 1, Some(1), Some(b'A'), b"BBBB", 0);
        let b2 = header(2, 2, Some(1), Some(b'A'), b"bbbb", 4);
        let mut r = AisReassembler::new();

        assert!(feed(&mut r, &a1, b"s:one,g:1-2-10").unwrap().is_none());
        assert!(feed(&mut r, &b1, b"s:two,g:1-2-10").unwrap().is_none());
        let second = feed(&mut r, &b2, b"g:2-2-10,s:two").unwrap().unwrap();
        let first = feed(&mut r, &a2, b"g:2-2-10,s:one").unwrap().unwrap();

        assert_eq!(
            (second.payload.as_slice(), second.fill_bits),
            (&b"BBBBbbbb"[..], 4)
        );
        assert_eq!(
            (first.payload.as_slice(), first.fill_bits),
            (&b"AAAAaaaa"[..], 2)
        );
        assert_eq!(r.held_partials(), 0);
    }

    #[test]
    fn the_same_stations_collide_on_the_header_key_without_a_group() {
        let mut r = AisReassembler::new();
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"AAAA", 0))
            .unwrap();
        r.feed_fragment(&header(2, 1, Some(1), Some(b'A'), b"BBBB", 0))
            .unwrap();
        assert_eq!(
            Some(discarded(DiscardCause::Replaced, 1, b'A', 1)),
            r.take_pending_error()
        );
    }

    #[test]
    fn a_later_fragment_without_a_source_joins_the_group() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(2, 1, Some(4), Some(b'A'), b"AA", 0),
            b"s:one,g:1-2-7",
        )
        .unwrap();
        let out = feed(
            &mut r,
            &header(2, 2, Some(4), Some(b'A'), b"BB", 0),
            b"g:2-2-7",
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.payload, b"AABB");
    }

    #[test]
    fn a_fragment_without_a_source_takes_the_oldest_group_that_waits_for_its_part() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"11", 0),
            b"s:one,g:1-2-7",
        )
        .unwrap();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"22", 0),
            b"s:two,g:1-2-7",
        )
        .unwrap();
        let out = feed(
            &mut r,
            &header(2, 2, Some(1), Some(b'A'), b"xx", 0),
            b"g:2-2-7",
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.payload, b"11xx");
        assert_eq!(r.held_partials(), 1);
    }

    #[test]
    fn a_group_that_disagrees_with_the_header_falls_back_to_the_header_key() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"AA", 0),
            b"g:1-3-7",
        )
        .unwrap();
        let out = feed(
            &mut r,
            &header(2, 2, Some(1), Some(b'A'), b"BB", 0),
            b"g:2-3-7",
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.payload, b"AABB");
    }

    #[test]
    fn a_malformed_group_falls_back_to_the_header_key() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"AA", 0),
            b"g:1-2",
        )
        .unwrap();
        let out = r
            .feed_fragment(&header(2, 2, Some(1), Some(b'A'), b"BB", 0))
            .unwrap()
            .unwrap();
        assert_eq!(out.payload, b"AABB");
    }

    #[test]
    fn a_group_partial_is_not_found_by_the_header_key() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"AA", 0),
            b"g:1-2-7",
        )
        .unwrap();
        assert_eq!(
            Err(AisError::ReassemblyOutOfOrder),
            r.feed_fragment(&header(2, 2, Some(1), Some(b'A'), b"BB", 0))
        );
        assert_eq!(1, r.held_partials());
    }

    #[test]
    fn a_new_first_fragment_replaces_the_open_partial_of_its_group() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"AA", 0),
            b"s:one,g:1-2-7",
        )
        .unwrap();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"BB", 0),
            b"s:one,g:1-2-7",
        )
        .unwrap();
        assert_eq!(
            Some(discarded(DiscardCause::Replaced, 1, b'A', 1)),
            r.take_pending_error()
        );
        assert_eq!(1, r.held_partials());
    }

    #[test]
    fn a_fragment_out_of_order_in_a_group_discards_the_partial() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(3, 1, Some(1), Some(b'A'), b"AA", 0),
            b"g:1-3-7",
        )
        .unwrap();
        assert_eq!(
            Err(AisError::ReassemblyOutOfOrder),
            feed(
                &mut r,
                &header(3, 3, Some(1), Some(b'A'), b"CC", 0),
                b"g:3-3-7"
            )
        );
        assert_eq!(
            Some(discarded(DiscardCause::OutOfOrder, 1, b'A', 1)),
            r.take_pending_error()
        );
        assert_eq!(0, r.held_partials());
    }

    #[test]
    fn group_partials_share_the_slots_and_the_timeout() {
        let mut r = AisReassembler::with_timeout_ms(2, 1_000);
        r.tick(0);
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"11", 0),
            b"g:1-2-1",
        )
        .unwrap();
        feed(
            &mut r,
            &header(2, 1, Some(2), Some(b'A'), b"22", 0),
            b"g:1-2-2",
        )
        .unwrap();
        feed(
            &mut r,
            &header(2, 1, Some(3), Some(b'A'), b"33", 0),
            b"g:1-2-3",
        )
        .unwrap();
        assert_eq!(
            Some(discarded(DiscardCause::Evicted, 1, b'A', 1)),
            r.take_pending_error()
        );
        r.tick(2_000);
        assert_eq!(0, r.held_partials());
        assert!(r.take_pending_error().is_some());
        assert!(r.take_pending_error().is_some());
        assert!(r.take_pending_error().is_none());
    }

    #[test]
    fn the_payload_carries_the_tag_block_of_the_first_fragment() {
        let mut r = AisReassembler::new();
        feed(
            &mut r,
            &header(2, 1, Some(1), Some(b'A'), b"AA", 0),
            b"s:one,c:5,g:1-2-7",
        )
        .unwrap();
        let out = feed(
            &mut r,
            &header(2, 2, Some(1), Some(b'A'), b"BB", 0),
            b"g:2-2-7,c:6",
        )
        .unwrap()
        .unwrap();
        let tag = out.tag_block.unwrap();
        assert_eq!(b"s:one,c:5,g:1-2-7", tag.content.as_slice());
        assert!(tag.checksum_ok);

        let single = feed(&mut r, &header(1, 1, None, None, b"X", 0), b"s:x")
            .unwrap()
            .unwrap();
        assert_eq!(b"s:x", single.tag_block.unwrap().content.as_slice());
        let plain = r
            .feed_fragment(&header(1, 1, None, None, b"X", 0))
            .unwrap()
            .unwrap();
        assert_eq!(None, plain.tag_block);
    }
}
