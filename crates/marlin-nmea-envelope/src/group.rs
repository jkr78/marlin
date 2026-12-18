//! TAG block groups: the assembler that links the lines a `g:` field
//! groups, the group it yields, and the record of a discard.

use alloc::{collections::VecDeque, vec::Vec};
use core::fmt;

use crate::{
    parser,
    tag_block::{last_value, split_run, whole_number},
    EnvelopeGroupError, Grouping, Line, TagBlock,
};

/// Default number of open groups a [`TagBlockGroupAssembler`] holds
/// before it evicts the oldest.
pub const DEFAULT_MAX_OPEN_GROUPS: usize = 16;

/// Default number of lines a [`TagBlockGroupAssembler`] takes in one
/// TAG block group.
pub const DEFAULT_MAX_GROUP_LINES: u32 = 16;

/// Assembler of TAG block groups: the lines that NMEA 0183 4.10 (7.7)
/// links with a `g:` field.
///
/// Feed it every [`Line`] a source yields, in the order sent. A line
/// with no `g:` field is not its concern and is not copied. A line of a
/// group is held until the last line of the group arrives, and the
/// group is then returned as one [`TagBlockGroup`]: a sentence of it
/// whose `s:` or `c:` was sent on another line reads them from the
/// group.
///
/// ```
/// use marlin_nmea_envelope::{Grouped, Streaming, TagBlockGroupAssembler};
///
/// let mut source = Streaming::new();
/// let mut assembler = TagBlockGroupAssembler::new();
/// source.feed(b"\\g:1-2-7,s:r1,c:1577836800*3B\\!AIVDM,2,1,3,A,55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,0*3D\r\n");
/// source.feed(b"\\g:2-2-7*6A\\!AIVDM,2,2,3,A,1@0000000000000,2*56\r\n");
/// source.feed(b"$GPGGA,123519*77\r\n");
///
/// let mut ungrouped = 0;
/// let mut groups = Vec::new();
/// while let Some(line) = source.next_line() {
///     let Ok(line) = line else { continue };
///     match assembler.feed(&line) {
///         // Not a line of a group: `line` is the caller's to use.
///         Ok(Grouped::NotGrouped) => ungrouped += 1,
///         // Held until the rest of its group arrives.
///         Ok(Grouped::Held) => {}
///         Ok(Grouped::Complete(group)) => groups.push(group),
///         // The line claims a group it cannot join.
///         Err(_) => {}
///     }
///     // A fed line can discard an open group. Drain after every feed.
///     while let Some(discarded) = assembler.take_discard() {
///         let _ = discarded.cause();
///     }
/// }
///
/// assert_eq!(ungrouped, 1);
/// assert_eq!(groups.len(), 1);
/// // The second line carried `g:` alone; the group gives it the rest.
/// assert_eq!(groups[0].len(), 2);
/// assert_eq!(groups[0].source(), Some(b"r1".as_slice()));
/// assert_eq!(groups[0].unix_time(), Some(1_577_836_800));
/// ```
///
/// # Order
///
/// The lines of a group arrive in order. The line numbered 1 opens the
/// group, and each later line is the next number with the same total.
/// The last one completes the group. A group of one line is complete at
/// once. Lines with no `g:` field, and the lines of other groups, may
/// stand between the lines of a group.
///
/// # Errors
///
/// [`feed`](Self::feed) returns an error for a line that claims a group
/// and cannot join it:
///
/// - [`EnvelopeGroupError::InvalidGrouping`]: its `g:` field does not
///   read.
/// - [`EnvelopeGroupError::LineOutOfOrder`]: it is not the line its
///   group expects next, or it is not a first line and no group is open
///   on its group code. A first line is never out of order.
/// - [`EnvelopeGroupError::TooManyLines`]: it is a first line and its
///   total is above [`max_lines`](Self::max_lines).
///
/// That result speaks for the fed line only, and the line is not held:
/// the caller still has it. An open group that is discarded is reported
/// apart from it, as a [`DiscardedGroup`] from
/// [`take_discard`](Self::take_discard), whatever the
/// [`GroupDiscardCause`]. A line that is out of order on an open group
/// therefore gives two results: its own error, then the group's record.
///
/// A TAG block whose checksum mismatched rejects nothing here either
/// (ADR-0006): its `g:` is read, and the group says whether every
/// checksum matched, as [`TagBlockGroup::checksums_ok`].
///
/// # Accounting for every line
///
/// Every line fed ends in exactly one of five places:
///
/// 1. answered [`Grouped::NotGrouped`],
/// 2. a complete [`TagBlockGroup`],
/// 3. an `Err` returned for that line,
/// 4. the lines of a [`DiscardedGroup`],
/// 5. an open group, still held.
///
/// [`held_lines`](Self::held_lines) reads the last term. The discard
/// records own their lines and wait in a queue with no limit, so a
/// caller drains [`take_discard`](Self::take_discard) after every
/// [`feed`](Self::feed) and every [`tick`](Self::tick): a feed discards
/// at most one group.
///
/// # One sender per assembler
///
/// A group is known by its group code alone, since the later lines of a
/// group usually carry no `s:`. Each sender counts its own codes, so a
/// feed that interleaves the groups of two senders can put two groups
/// on one code: the second first line then replaces the first group, or
/// a line of one is out of order in the other. A feed that merges
/// senders and keeps the lines of each group together is as safe as one
/// sender; split any other by sender first, one assembler each.
#[derive(Debug)]
pub struct TagBlockGroupAssembler {
    /// The open groups, the longest-standing first.
    open: Vec<OpenGroup>,
    max_open_groups: usize,
    max_lines: u32,
    /// Caller-supplied age limit in monotonic milliseconds. `None`
    /// means no open group times out; only eviction applies.
    timeout_ms: Option<u64>,
    /// The clock as of the last [`tick`](TagBlockGroupAssembler::tick),
    /// in monotonic milliseconds. `None` until the first tick; groups
    /// opened before then carry no stamp.
    now_ms: Option<u64>,
    /// Discard records waiting for
    /// [`take_discard`](TagBlockGroupAssembler::take_discard), oldest
    /// first, one per discarded group.
    discards: VecDeque<DiscardedGroup>,
}

impl TagBlockGroupAssembler {
    /// Construct an assembler with [`DEFAULT_MAX_OPEN_GROUPS`] slots
    /// that takes groups of up to [`DEFAULT_MAX_GROUP_LINES`] lines,
    /// with no age limit.
    #[must_use]
    pub fn new() -> Self {
        Self::with_limits(DEFAULT_MAX_OPEN_GROUPS, DEFAULT_MAX_GROUP_LINES)
    }

    /// Construct an assembler with caller-specified limits: the number
    /// of open groups it holds before it evicts the oldest, and the
    /// number of lines it takes in one group. Each must be at least 1;
    /// a value of 0 is treated as 1 to keep the assembler functional.
    ///
    /// The two bound the lines held, and the source bounds a line: an
    /// assembler holds at most `max_open_groups * max_lines` lines in
    /// its open groups.
    #[must_use]
    pub fn with_limits(max_open_groups: usize, max_lines: u32) -> Self {
        let max_open_groups = max_open_groups.max(1);
        Self {
            open: Vec::new(),
            max_open_groups,
            max_lines: max_lines.max(1),
            timeout_ms: None,
            now_ms: None,
            discards: VecDeque::new(),
        }
    }

    /// Construct an assembler with both limits and a timeout: an open
    /// group that waited longer than `timeout_ms` for its next line is
    /// discarded. Callers advance the clock with [`tick`](Self::tick)
    /// before feeding lines.
    ///
    /// The library itself never calls a clock: time is the caller's
    /// responsibility, which keeps the crate `#![no_std]` and sans-I/O
    /// (ADR-0004).
    #[must_use]
    pub fn with_timeout_ms(max_open_groups: usize, max_lines: u32, timeout_ms: u64) -> Self {
        let mut assembler = Self::with_limits(max_open_groups, max_lines);
        assembler.timeout_ms = Some(timeout_ms);
        assembler
    }

    /// Maximum number of open groups this assembler holds before it
    /// evicts the oldest.
    #[must_use]
    pub fn max_open_groups(&self) -> usize {
        self.max_open_groups
    }

    /// Maximum number of lines this assembler takes in one group.
    #[must_use]
    pub fn max_lines(&self) -> u32 {
        self.max_lines
    }

    /// The age limit past which an open group times out, in monotonic
    /// milliseconds. `None` means no timeout.
    #[must_use]
    pub fn timeout_ms(&self) -> Option<u64> {
        self.timeout_ms
    }

    /// Replace the age limit. Pass `None` for no timeout; stamped
    /// groups keep their stamps, but no tick discards them until a new
    /// limit is set.
    pub fn set_timeout_ms(&mut self, timeout_ms: Option<u64>) {
        self.timeout_ms = timeout_ms;
    }

    /// Number of groups currently open.
    #[must_use]
    pub fn open_groups(&self) -> usize {
        self.open.len()
    }

    /// Number of lines in the groups currently open: the "held" term of
    /// the accounting on [`TagBlockGroupAssembler`].
    #[must_use]
    pub fn held_lines(&self) -> usize {
        self.open.iter().map(|group| group.lines.len()).sum()
    }

    /// Pop the oldest queued discard record. Drain it after every
    /// [`feed`](Self::feed) and every [`tick`](Self::tick): the records
    /// own the lines of the groups they report, and the queue has no
    /// limit.
    pub fn take_discard(&mut self) -> Option<DiscardedGroup> {
        self.discards.pop_front()
    }

    /// Feed one line.
    ///
    /// The open group it opens or joins is stamped with the clock as of
    /// the last [`tick`](Self::tick). Before the first tick there is no
    /// stamp, and a group with no stamp never times out.
    ///
    /// A sentence is held as the bytes it was sent as: its TAG block
    /// run and its [`raw`](crate::RawSentence::raw). One built by hand
    /// is read back from those, so its other parts must agree with
    /// them, as [`RawSentence::new`](crate::RawSentence::new) asks. A
    /// `raw` with no `*` and no line end in it is read back as a
    /// sentence with no checksum, whatever `checksum_ok` it was built
    /// with.
    ///
    /// Returns:
    /// - `Ok(Grouped::NotGrouped)`: the line has no `g:` field. Nothing
    ///   was copied.
    /// - `Ok(Grouped::Held)`: the line opened a group or joined one that
    ///   waits for more.
    /// - `Ok(Grouped::Complete(group))`: the line was the last of its
    ///   group.
    ///
    /// # Errors
    ///
    /// An [`EnvelopeGroupError`] for a line that claims a group and
    /// cannot join it; the type docs list the three.
    pub fn feed(&mut self, line: &Line<'_>) -> Result<Grouped, EnvelopeGroupError> {
        let Some(grouping) = line.tag_blocks().grouping()? else {
            return Ok(Grouped::NotGrouped);
        };

        if grouping.line == 1 {
            self.open_new_group(grouping, line)
        } else {
            self.join_open_group(grouping, line)
        }
    }

    /// Advance the clock to `now_ms` and discard any open group whose
    /// last-touched stamp is older than
    /// [`timeout_ms`](Self::timeout_ms). Each one queues a
    /// [`GroupDiscardCause::TimedOut`] record for
    /// [`take_discard`](Self::take_discard). Lines fed after this call
    /// are stamped with `now_ms`.
    ///
    /// A group opened before the first tick has no stamp and is immune
    /// until a line joins it after a tick, which stamps it with that
    /// clock. Nothing times out when `timeout_ms` is `None`; the clock
    /// still advances.
    pub fn tick(&mut self, now_ms: u64) {
        self.now_ms = Some(now_ms);
        let Some(timeout) = self.timeout_ms else {
            return;
        };
        let discards = &mut self.discards;
        self.open.retain_mut(|group| {
            let timed_out = group
                .last_touched_ms
                .is_some_and(|touched| now_ms.saturating_sub(touched) > timeout);
            if timed_out {
                discards.push_back(group.discard_record(GroupDiscardCause::TimedOut));
            }
            !timed_out
        });
    }

    /// Open a group for a first line, replacing one already open on its
    /// group code. A group of one line is complete here.
    fn open_new_group(
        &mut self,
        grouping: Grouping,
        line: &Line<'_>,
    ) -> Result<Grouped, EnvelopeGroupError> {
        if grouping.total > self.max_lines {
            return Err(EnvelopeGroupError::TooManyLines {
                total: grouping.total,
                max_lines: self.max_lines,
            });
        }

        // Replacement: a group already open on the code was cut short
        // by this first line. One code has at most one open group.
        if let Some(index) = self
            .open
            .iter()
            .position(|group| group.code == grouping.code)
        {
            self.discard_at(index, GroupDiscardCause::Replaced);
        }

        let mut lines = HeldLines::default();
        lines.push(line);
        if grouping.total == 1 {
            return Ok(Grouped::Complete(TagBlockGroup {
                code: grouping.code,
                lines,
            }));
        }

        // Eviction: with every slot full, the oldest group goes (index 0
        // is the longest-standing; len >= max_open_groups >= 1).
        if self.open.len() >= self.max_open_groups {
            self.discard_at(0, GroupDiscardCause::Evicted);
        }

        self.open.push(OpenGroup {
            code: grouping.code,
            total: grouping.total,
            next_expected: 2,
            lines,
            last_touched_ms: self.now_ms,
        });
        Ok(Grouped::Held)
    }

    /// Add a later line to the open group on its group code.
    /// `grouping.line` is 2 or more here.
    fn join_open_group(
        &mut self,
        grouping: Grouping,
        line: &Line<'_>,
    ) -> Result<Grouped, EnvelopeGroupError> {
        let Some((index, group)) = self
            .open
            .iter_mut()
            .enumerate()
            .find(|(_, group)| group.code == grouping.code)
        else {
            return Err(EnvelopeGroupError::LineOutOfOrder);
        };

        if group.total != grouping.total || group.next_expected != grouping.line {
            // The error speaks for the fed line; the group it broke gets
            // its own record.
            self.discard_at(index, GroupDiscardCause::OutOfOrder);
            return Err(EnvelopeGroupError::LineOutOfOrder);
        }

        group.lines.push(line);
        group.next_expected = group.next_expected.saturating_add(1);
        // Refresh the age stamp. A group opened before the first tick
        // picks up a stamp on its first line after one.
        group.last_touched_ms = self.now_ms;

        if grouping.line < group.total {
            return Ok(Grouped::Held);
        }
        let complete = self.open.remove(index);
        Ok(Grouped::Complete(TagBlockGroup {
            code: complete.code,
            lines: complete.lines,
        }))
    }

    /// Discard the open group at `index`, which is in range, and queue
    /// its record.
    fn discard_at(&mut self, index: usize, cause: GroupDiscardCause) {
        let mut group = self.open.remove(index);
        self.discards.push_back(group.discard_record(cause));
    }
}

impl Default for TagBlockGroupAssembler {
    fn default() -> Self {
        Self::new()
    }
}

/// What a [`TagBlockGroupAssembler`] answers for a fed line. The three
/// answers are all there are, so a `match` on them needs no wildcard.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Grouped {
    /// The line has no `g:` field and belongs to no TAG block group.
    /// The assembler kept nothing of it.
    NotGrouped,

    /// The line is held in an open group that waits for more lines.
    Held,

    /// The line was the last of its TAG block group, which is complete.
    Complete(TagBlockGroup),
}

/// A complete TAG block group: its lines, in the order sent, and what
/// their TAG blocks say when read as one sequence.
///
/// NMEA 0183 4.10 gives `s:` and `d:` once for a group, on any line of
/// it (7.9.6, 7.9.2), and feeds send `c:` on the first line alone. So
/// the readers here take every TAG block of every line in the order
/// sent, the last occurrence of a code winning, as
/// [`TagBlocks`](crate::TagBlocks) reads a run. Each line stays
/// readable on its own through [`lines`](Self::lines).
///
/// The group owns a copy of its lines, as sent.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TagBlockGroup {
    code: u32,
    lines: HeldLines,
}

impl TagBlockGroup {
    /// The group code its lines gave.
    #[must_use]
    pub fn code(&self) -> u32 {
        self.code
    }

    /// How many lines the group has: the total its lines gave.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether the group has no line. Never true: a group has at least
    /// one.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.len() == 0
    }

    /// The lines of the group in the order sent, each as the source
    /// yielded it: a sentence with its TAG block run, or a lone TAG
    /// block run.
    ///
    /// A line is read again from the bytes it was held as. A sentence
    /// built by hand whose `raw` does not parse is counted by
    /// [`len`](Self::len) and not yielded here;
    /// [`TagBlockGroupAssembler::feed`] says why.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        self.lines.iter()
    }

    /// The fields of every TAG block of every line as `(code, value)`
    /// pairs, in the order sent. See [`TagBlock::fields`] for how one
    /// TAG block is read.
    pub fn fields(&self) -> impl Iterator<Item = (&[u8], &[u8])> {
        self.lines
            .tag_blocks()
            .flat_map(|tag_block| tag_block.fields())
    }

    /// The source identification of the group: the value of the last
    /// `s:` field among its lines, as sent. `None` if no line has one.
    ///
    /// A relay adds its TAG block last on a line, so when a relay tagged
    /// the last line that gives `s:`, this is the relay's source, as
    /// [`TagBlocks::source`](crate::TagBlocks::source) is for a run.
    #[must_use]
    pub fn source(&self) -> Option<&[u8]> {
        last_value(self.fields(), b"s")
    }

    /// The UNIX time of the group: the value of the last `c:` field
    /// among its lines, in seconds or in milliseconds as
    /// [`TagBlock::unix_time`] explains.
    ///
    /// `None` if no line has a `c:` field, or if the last one is not
    /// one or more ASCII digits that fit a `u64`: an earlier `c:` does
    /// not stand in for it.
    #[must_use]
    pub fn unix_time(&self) -> Option<u64> {
        whole_number(last_value(self.fields(), b"c")?)
    }

    /// Whether the checksum of every TAG block of every line matched.
    ///
    /// NMEA 0183 4.10 (7.5) rules that a group is in error when the
    /// checksum of any TAG block of it fails. The assembler yields the
    /// group all the same (ADR-0006); a caller that follows the rule
    /// drops a group for which this is `false`.
    #[must_use]
    pub fn checksums_ok(&self) -> bool {
        self.lines
            .tag_blocks()
            .all(|tag_block| tag_block.checksum_ok)
    }
}

/// The record of one open group that a [`TagBlockGroupAssembler`]
/// discarded: why, its group code, and the lines it held.
///
/// NMEA 0183 4.10 (7.7) rules that no line of a group is used unless
/// the whole group is. The lines are handed back all the same, since
/// each was a line the source yielded: a caller that follows the rule
/// drops them, and one that would sooner keep a position report than
/// lose it to a missing line reads them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DiscardedGroup {
    cause: GroupDiscardCause,
    code: u32,
    lines: HeldLines,
}

impl DiscardedGroup {
    /// Why the group was discarded.
    #[must_use]
    pub fn cause(&self) -> GroupDiscardCause {
        self.cause
    }

    /// The group code of the group.
    #[must_use]
    pub fn code(&self) -> u32 {
        self.code
    }

    /// How many lines the group held when it was discarded. A line that
    /// was out of order is not among them: it has its own
    /// [`EnvelopeGroupError::LineOutOfOrder`].
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether the group held no line. Never true: an open group holds
    /// at least its first line.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.len() == 0
    }

    /// The lines the group held, in the order sent, each as the source
    /// yielded it. As for [`TagBlockGroup::lines`], a sentence built by
    /// hand whose `raw` does not parse is counted and not yielded.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        self.lines.iter()
    }
}

/// Why a [`TagBlockGroupAssembler`] discarded an open group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GroupDiscardCause {
    /// Replacement: a new first line arrived on the group's group code.
    Replaced,

    /// Timeout: the group waited longer than the age limit for its next
    /// line.
    TimedOut,

    /// Eviction: the group was the oldest when a new one opened with
    /// every slot full.
    Evicted,

    /// A line arrived on the group's group code with a line number or a
    /// total the group did not expect. A number the group already holds
    /// is one of these. A first line is not: see
    /// [`Replaced`](Self::Replaced).
    OutOfOrder,
}

impl fmt::Display for GroupDiscardCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Replaced => "replaced",
            Self::TimedOut => "timed out",
            Self::Evicted => "evicted",
            Self::OutOfOrder => "out of order",
        })
    }
}

/// A TAG block group whose lines have not all arrived.
#[derive(Debug)]
struct OpenGroup {
    code: u32,
    total: u32,
    /// The number of the next line the group expects.
    next_expected: u32,
    lines: HeldLines,
    /// The assembler's clock when the last line was seen. `None` means
    /// every line of the group arrived before the first
    /// [`tick`](TagBlockGroupAssembler::tick): the group does not time
    /// out, and eviction still applies.
    last_touched_ms: Option<u64>,
}

impl OpenGroup {
    /// The discard record for this group. It takes the lines, so the
    /// group is left with none and is dropped by the caller.
    fn discard_record(&mut self, cause: GroupDiscardCause) -> DiscardedGroup {
        DiscardedGroup {
            cause,
            code: self.code,
            lines: core::mem::take(&mut self.lines),
        }
    }
}

/// Lines held as the bytes they were sent as.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
struct HeldLines {
    /// The lines back to back: for each, its TAG block run, then its
    /// sentence if it has one. No line end stands between them.
    bytes: Vec<u8>,
    /// Where each line ends in `bytes`.
    ends: Vec<usize>,
}

impl HeldLines {
    /// Copy `line` in, after the lines already held.
    fn push(&mut self, line: &Line<'_>) {
        self.bytes.extend_from_slice(line.tag_blocks().as_bytes());
        if let Line::Sentence(sentence) = line {
            self.bytes.extend_from_slice(sentence.raw);
        }
        self.ends.push(self.bytes.len());
    }

    fn len(&self) -> usize {
        self.ends.len()
    }

    /// The bytes of each line, in the order held.
    fn as_sent(&self) -> impl Iterator<Item = &[u8]> {
        let mut start = 0;
        self.ends.iter().filter_map(move |&end| {
            let line = self.bytes.get(start..end);
            start = end;
            line
        })
    }

    /// The lines, each read again from its bytes. A line that a source
    /// yielded reads back as itself.
    fn iter(&self) -> impl Iterator<Item = Line<'_>> {
        self.as_sent()
            .filter_map(|line| parser::read_line(line).ok())
    }

    /// Every TAG block of every line, in the order held.
    fn tag_blocks(&self) -> impl Iterator<Item = TagBlock<'_>> {
        self.as_sent()
            .filter_map(|line| split_run(line).ok())
            .flat_map(|(run, _)| run.iter())
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use alloc::vec::Vec;

    use super::{
        DiscardedGroup, GroupDiscardCause, Grouped, TagBlockGroup, TagBlockGroupAssembler,
        DEFAULT_MAX_GROUP_LINES, DEFAULT_MAX_OPEN_GROUPS,
    };
    use crate::{
        parse_line,
        testing::{
            build_sentence, build_with_delim_and_term, build_with_tag as tagged, closed_tag_block,
            closed_tag_block_with_bad_checksum, concat,
        },
        ChecksumPolicy, EnvelopeGroupError, Line, OneShot, RawSentence, Streaming, TagBlocks,
    };

    /// The line that `bytes` hold.
    fn line(bytes: &[u8]) -> Line<'_> {
        parse_line(bytes).unwrap()
    }

    /// Feed `bytes` as one line and return the answer.
    fn feed(
        assembler: &mut TagBlockGroupAssembler,
        bytes: &[u8],
    ) -> Result<Grouped, EnvelopeGroupError> {
        assembler.feed(&line(bytes))
    }

    /// The group that completing `answer` holds.
    fn complete(answer: Result<Grouped, EnvelopeGroupError>) -> TagBlockGroup {
        match answer {
            Ok(Grouped::Complete(group)) => group,
            other => panic!("not a complete group: {other:?}"),
        }
    }

    /// Every queued discard record, oldest first.
    fn discards(assembler: &mut TagBlockGroupAssembler) -> Vec<DiscardedGroup> {
        core::iter::from_fn(|| assembler.take_discard()).collect()
    }

    // -----------------------------------------------------------------
    // The three answers
    // -----------------------------------------------------------------

    #[test]
    fn a_line_with_no_g_field_is_not_grouped_and_nothing_is_held() {
        let mut assembler = TagBlockGroupAssembler::new();

        for bytes in [
            build_sentence(b"GPGGA,1"),
            tagged(b"s:r1,c:1577836800", b"GPGGA,1"),
            closed_tag_block(b"c:1577836800"),
        ] {
            assert_eq!(feed(&mut assembler, &bytes), Ok(Grouped::NotGrouped));
        }

        assert_eq!(assembler.open_groups(), 0);
        assert_eq!(assembler.held_lines(), 0);
        assert_eq!(assembler.take_discard(), None);
    }

    #[test]
    fn a_group_is_held_until_its_last_line_and_then_yielded_whole() {
        let first = tagged(b"g:1-2-7,s:r1,c:1577836800", b"AIVDM,2,1,3,A,x,0");
        let second = tagged(b"g:2-2-7", b"AIVDM,2,2,3,A,y,2");
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(feed(&mut assembler, &first), Ok(Grouped::Held));
        assert_eq!(assembler.open_groups(), 1);
        assert_eq!(assembler.held_lines(), 1);
        let group = complete(feed(&mut assembler, &second));

        assert_eq!(group.code(), 7);
        assert_eq!(group.len(), 2);
        assert!(!group.is_empty());
        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines, [line(&first), line(&second)]);
        assert_eq!(assembler.open_groups(), 0);
        assert_eq!(assembler.held_lines(), 0);
        assert_eq!(assembler.take_discard(), None);
    }

    #[test]
    fn a_group_of_one_line_is_complete_at_once() {
        let only = tagged(b"g:1-1-7,s:r1", b"GPGGA,1");
        let mut assembler = TagBlockGroupAssembler::new();

        let group = complete(feed(&mut assembler, &only));

        assert_eq!(group.len(), 1);
        assert_eq!(group.lines().next(), Some(line(&only)));
        assert_eq!(assembler.open_groups(), 0);
    }

    #[test]
    fn a_group_may_open_with_a_lone_tag_block_run() {
        // The shape of NMEA 0183 4.10 (7.11): the first line carries the
        // TAG block fields of the group and no sentence.
        let first = closed_tag_block(b"g:1-3-1234,s:r3669961,c:1120959341");
        let second = tagged(b"g:2-3-1234", b"AIVDM,1,1,,A,x,0");
        let third = tagged(b"g:3-3-1234", b"AIVSI,r3669961,1,013536.96,1,-98,14");
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(feed(&mut assembler, &first), Ok(Grouped::Held));
        assert_eq!(feed(&mut assembler, &second), Ok(Grouped::Held));
        let group = complete(feed(&mut assembler, &third));

        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines, [line(&first), line(&second), line(&third)]);
        assert!(matches!(lines[0], Line::TagBlocks(_)));
        assert_eq!(group.source(), Some(b"r3669961".as_slice()));
        assert_eq!(group.unix_time(), Some(1_120_959_341));
    }

    #[test]
    fn a_group_may_hold_two_fragments_and_a_status_sentence() {
        // The shape of a USCG NAIS feed: `s:` and `c:` on the first line
        // alone, and a `$--VSI` grouped with the fragments it reports on.
        let first = concat(&[
            &closed_tag_block(b"g:1-3-6417,n:4504,s:D13MN-PS-MTEBS1,c:1428451206"),
            &build_with_delim_and_term(b'!', b"SAVDM,2,1,3,A,x,0", b""),
        ]);
        let second = concat(&[
            &closed_tag_block(b"g:2-3-6417,n:4505"),
            &build_with_delim_and_term(b'!', b"SAVDM,2,2,3,A,y,2", b""),
        ]);
        let third = tagged(b"g:3-3-6417,n:4506", b"SAVSI,D13MN-PS-MTEBS1,3,193006,2");
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(feed(&mut assembler, &first), Ok(Grouped::Held));
        assert_eq!(feed(&mut assembler, &second), Ok(Grouped::Held));
        assert_eq!(assembler.open_groups(), 1);
        assert_eq!(assembler.held_lines(), 2);
        let group = complete(feed(&mut assembler, &third));

        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines, [line(&first), line(&second), line(&third)]);
        assert_eq!(group.code(), 6417);
        assert_eq!(group.source(), Some(b"D13MN-PS-MTEBS1".as_slice()));
        assert_eq!(group.unix_time(), Some(1_428_451_206));
    }

    #[test]
    fn a_group_may_hold_a_lone_tag_block_run_between_two_sentences() {
        let first = tagged(b"g:1-3-34,s:TI0001", b"TIROT,0.0,A");
        let second = closed_tag_block(b"g:2-3-34,t:note");
        let third = tagged(b"g:3-3-34", b"TIROT,0.1,A");
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(feed(&mut assembler, &first), Ok(Grouped::Held));
        assert_eq!(feed(&mut assembler, &second), Ok(Grouped::Held));
        let group = complete(feed(&mut assembler, &third));

        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines, [line(&first), line(&second), line(&third)]);
        assert!(matches!(lines[1], Line::TagBlocks(_)));
    }

    #[test]
    fn a_group_may_hold_a_lone_tag_block_run_as_its_last_line() {
        let first = tagged(b"g:1-2-34,s:TI0001", b"TIROT,0.0,A");
        let second = closed_tag_block(b"g:2-2-34,t:note");
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(feed(&mut assembler, &first), Ok(Grouped::Held));
        let group = complete(feed(&mut assembler, &second));

        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines, [line(&first), line(&second)]);
    }

    #[test]
    fn an_encapsulation_sentence_and_several_tag_blocks_read_back_as_sent() {
        // A relayed line: the relay's TAG block stands last in the run.
        let first = concat(&[
            &closed_tag_block(b"g:1-2-6417,n:4504,s:D13MN-PS-MTEBS1,c:1428451206"),
            &closed_tag_block(b"s:relay"),
            &build_with_delim_and_term(b'!', b"SAVDM,2,1,3,A,x,0", b""),
        ]);
        let second = concat(&[
            &closed_tag_block(b"g:2-2-6417,n:4505"),
            &build_with_delim_and_term(b'!', b"SAVDM,2,2,3,A,y,2", b""),
        ]);
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(feed(&mut assembler, &first), Ok(Grouped::Held));
        let group = complete(feed(&mut assembler, &second));

        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines, [line(&first), line(&second)]);
        let Line::Sentence(sentence) = &lines[0] else {
            panic!("the first line is not a sentence");
        };
        assert_eq!(sentence.start_delimiter, b'!');
        assert_eq!(sentence.tag_blocks.len(), 2);
        // The TAG blocks of one line are read in the order sent too: the
        // relay's `s:` is the last one of the group.
        assert_eq!(group.source(), Some(b"relay".as_slice()));
        let codes: Vec<&[u8]> = group.fields().map(|(code, _)| code).collect();
        assert_eq!(codes, [b"g".as_slice(), b"n", b"s", b"c", b"s", b"g", b"n"]);
    }

    #[test]
    fn lines_with_no_g_field_may_stand_between_the_lines_of_a_group() {
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-2-7", b"GPGGA,1")),
            Ok(Grouped::Held)
        );
        assert_eq!(
            feed(&mut assembler, &build_sentence(b"INHDT,99.0,T")),
            Ok(Grouped::NotGrouped)
        );
        let group = complete(feed(&mut assembler, &tagged(b"g:2-2-7", b"GPGGA,2")));

        assert_eq!(group.len(), 2);
    }

    #[test]
    fn two_groups_with_different_codes_may_interleave() {
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-2-7,s:a", b"GPGGA,1")),
            Ok(Grouped::Held)
        );
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-2-8,s:b", b"GPGGA,2")),
            Ok(Grouped::Held)
        );
        assert_eq!(assembler.open_groups(), 2);
        let seven = complete(feed(&mut assembler, &tagged(b"g:2-2-7", b"GPGGA,3")));
        let eight = complete(feed(&mut assembler, &tagged(b"g:2-2-8", b"GPGGA,4")));

        assert_eq!((seven.code(), seven.source()), (7, Some(b"a".as_slice())));
        assert_eq!((eight.code(), eight.source()), (8, Some(b"b".as_slice())));
        assert_eq!(assembler.take_discard(), None);
    }

    #[test]
    fn a_zero_padded_group_code_is_the_same_group() {
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-2-05649", b"GPGGA,1")),
            Ok(Grouped::Held)
        );
        let group = complete(feed(&mut assembler, &tagged(b"g:2-2-5649", b"GPGGA,2")));

        assert_eq!(group.code(), 5649);
    }

    #[test]
    fn a_group_code_opens_again_after_its_group_completed() {
        let mut assembler = TagBlockGroupAssembler::new();

        for _ in 0..2 {
            assert_eq!(
                feed(&mut assembler, &tagged(b"g:1-2-7", b"GPGGA,1")),
                Ok(Grouped::Held)
            );
            complete(feed(&mut assembler, &tagged(b"g:2-2-7", b"GPGGA,2")));
        }

        assert_eq!(assembler.take_discard(), None);
    }

    // -----------------------------------------------------------------
    // Reading a group
    // -----------------------------------------------------------------

    #[test]
    fn a_group_gives_back_a_sentence_that_was_yielded_with_no_checksum() {
        // The second line of the group has no checksum: a source whose
        // checksum policy is `Optional` yields it.
        let first = tagged(b"g:1-2-7,s:r1", b"GPGGA,1");
        let second = concat(&[&closed_tag_block(b"g:2-2-7"), b"$GPGLL,2"]);
        let mut source = OneShot::new().with_checksum_policy(ChecksumPolicy::Optional);
        let mut assembler = TagBlockGroupAssembler::new();

        source.feed(&first);
        let held = assembler.feed(&source.next_line().unwrap().unwrap());
        assert_eq!(held, Ok(Grouped::Held));
        source.feed(&second);
        let group = complete(assembler.feed(&source.next_line().unwrap().unwrap()));

        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines.len(), 2);
        let Some(Line::Sentence(last)) = lines.last() else {
            panic!("the second line is not a sentence: {lines:?}");
        };
        assert_eq!(last.raw, b"$GPGLL,2");
        assert!(!last.checksum_ok);
        assert_eq!(last.tag_blocks.as_bytes(), closed_tag_block(b"g:2-2-7"));
    }

    #[test]
    fn a_group_gives_back_a_sentence_with_a_line_end_in_its_body_whole() {
        // Non-conforming, and `parse_line` accepts it: the frame marks
        // where the sentence ends, and its `*` stands after the line end.
        let first = tagged(b"g:1-2-7", b"GPGGA,1\r\n,2");
        let second = tagged(b"g:2-2-7", b"GPGLL,3");
        let mut assembler = TagBlockGroupAssembler::new();

        assert_eq!(feed(&mut assembler, &first), Ok(Grouped::Held));
        let group = complete(feed(&mut assembler, &second));

        let lines: Vec<Line<'_>> = group.lines().collect();
        assert_eq!(lines, [line(&first), line(&second)]);
    }

    #[test]
    fn a_group_reads_its_fields_across_its_lines_in_the_order_sent() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler
            .feed(&line(&tagged(b"g:1-2-7,s:r1", b"GPGGA,1")))
            .unwrap();

        let group = complete(feed(&mut assembler, &tagged(b"g:2-2-7,n:9", b"GPGGA,2")));

        let fields: Vec<(&[u8], &[u8])> = group.fields().collect();
        assert_eq!(
            fields,
            [
                (b"g".as_slice(), b"1-2-7".as_slice()),
                (b"s", b"r1"),
                (b"g", b"2-2-7"),
                (b"n", b"9"),
            ]
        );
    }

    #[test]
    fn a_group_reads_the_last_s_and_c_among_its_lines() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler
            .feed(&line(&tagged(b"g:1-3-7,s:first,c:1", b"GPGGA,1")))
            .unwrap();
        assembler
            .feed(&line(&tagged(b"g:2-3-7,s:second,c:2", b"GPGGA,2")))
            .unwrap();

        let group = complete(feed(&mut assembler, &tagged(b"g:3-3-7", b"GPGGA,3")));

        assert_eq!(group.source(), Some(b"second".as_slice()));
        assert_eq!(group.unix_time(), Some(2));
    }

    #[test]
    fn a_group_with_no_s_and_no_c_reads_none() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,1")))
            .unwrap();

        let group = complete(feed(&mut assembler, &tagged(b"g:2-2-7", b"GPGGA,2")));

        assert_eq!(group.source(), None);
        assert_eq!(group.unix_time(), None);
    }

    #[test]
    fn an_unreadable_last_c_of_a_group_is_not_replaced_by_an_earlier_one() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler
            .feed(&line(&tagged(b"g:1-2-7,c:1577836800", b"GPGGA,1")))
            .unwrap();

        let group = complete(feed(
            &mut assembler,
            &tagged(b"g:2-2-7,c:later", b"GPGGA,2"),
        ));

        assert_eq!(group.unix_time(), None);
    }

    #[test]
    fn a_mismatched_tag_block_checksum_is_reported_and_rejects_nothing() {
        let clean = [
            tagged(b"g:1-2-7,s:r1", b"GPGGA,1"),
            tagged(b"g:2-2-7", b"GPGGA,2"),
        ];
        let spoiled = [
            tagged(b"g:1-2-8,s:r1", b"GPGGA,1"),
            concat(&[
                &closed_tag_block_with_bad_checksum(b"g:2-2-8"),
                &build_sentence(b"GPGGA,2"),
            ]),
        ];
        let mut assembler = TagBlockGroupAssembler::new();

        assembler.feed(&line(&clean[0])).unwrap();
        let clean_group = complete(feed(&mut assembler, &clean[1]));
        assembler.feed(&line(&spoiled[0])).unwrap();
        let spoiled_group = complete(feed(&mut assembler, &spoiled[1]));

        assert!(clean_group.checksums_ok());
        assert!(!spoiled_group.checksums_ok());
        assert_eq!(spoiled_group.len(), 2);
    }

    // -----------------------------------------------------------------
    // Errors for the fed line
    // -----------------------------------------------------------------

    #[test]
    fn an_unreadable_g_field_is_an_error_and_touches_no_group() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,1")))
            .unwrap();

        for bytes in [
            tagged(b"g:2-1-7", b"GPGGA,2"),
            tagged(b"g:x", b"GPGGA,2"),
            closed_tag_block(b"g:0-2-7"),
        ] {
            assert_eq!(
                feed(&mut assembler, &bytes),
                Err(EnvelopeGroupError::InvalidGrouping)
            );
        }

        assert_eq!(assembler.held_lines(), 1);
        assert_eq!(assembler.take_discard(), None);
    }

    #[test]
    fn a_later_line_with_no_open_group_is_out_of_order_and_discards_nothing() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,1")))
            .unwrap();

        // Another code: as when a stream starts inside a group.
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:2-2-8", b"GPGGA,2")),
            Err(EnvelopeGroupError::LineOutOfOrder)
        );

        assert_eq!(assembler.held_lines(), 1);
        assert_eq!(assembler.take_discard(), None);
    }

    #[test]
    fn a_line_that_is_not_the_next_one_is_out_of_order_and_discards_its_group() {
        for (broken, why) in [
            (b"g:3-3-7".as_slice(), "a line was skipped"),
            (b"g:2-4-7", "the total differs"),
        ] {
            let first = tagged(b"g:1-3-7,s:r1", b"GPGGA,1");
            let mut assembler = TagBlockGroupAssembler::new();
            assembler.feed(&line(&first)).unwrap();

            let answer = feed(&mut assembler, &tagged(broken, b"GPGGA,2"));

            assert_eq!(answer, Err(EnvelopeGroupError::LineOutOfOrder), "{why}");
            let record = assembler.take_discard().unwrap();
            assert_eq!(record.cause(), GroupDiscardCause::OutOfOrder, "{why}");
            assert_eq!(record.code(), 7);
            // The line that was out of order is not among the held ones.
            assert_eq!(record.len(), 1);
            assert!(!record.is_empty());
            let held: Vec<Line<'_>> = record.lines().collect();
            assert_eq!(held, [line(&first)]);
            assert_eq!(assembler.take_discard(), None);
            assert_eq!(assembler.open_groups(), 0);
        }
    }

    #[test]
    fn a_repeated_line_is_out_of_order() {
        let first = tagged(b"g:1-3-7", b"GPGGA,1");
        let second = tagged(b"g:2-3-7", b"GPGGA,2");
        let mut assembler = TagBlockGroupAssembler::new();
        assembler.feed(&line(&first)).unwrap();
        assembler.feed(&line(&second)).unwrap();

        assert_eq!(
            feed(&mut assembler, &second),
            Err(EnvelopeGroupError::LineOutOfOrder)
        );

        let record = assembler.take_discard().unwrap();
        assert_eq!(record.cause(), GroupDiscardCause::OutOfOrder);
        let held: Vec<Line<'_>> = record.lines().collect();
        assert_eq!(held, [line(&first), line(&second)]);
        // The group is gone, so its last line finds none open.
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:3-3-7", b"GPGGA,3")),
            Err(EnvelopeGroupError::LineOutOfOrder)
        );
        assert_eq!(assembler.take_discard(), None);
    }

    #[test]
    fn a_first_line_whose_total_is_above_the_limit_is_an_error_and_opens_nothing() {
        let mut assembler = TagBlockGroupAssembler::with_limits(4, 2);

        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-3-7", b"GPGGA,1")),
            Err(EnvelopeGroupError::TooManyLines {
                total: 3,
                max_lines: 2
            })
        );

        assert_eq!(assembler.open_groups(), 0);
        assert_eq!(assembler.take_discard(), None);
        // Its later lines find no group open.
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:2-3-7", b"GPGGA,2")),
            Err(EnvelopeGroupError::LineOutOfOrder)
        );
        // A group at the limit is taken.
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-2-8", b"GPGGA,1")),
            Ok(Grouped::Held)
        );
        complete(feed(&mut assembler, &tagged(b"g:2-2-8", b"GPGGA,2")));
    }

    #[test]
    fn a_first_line_above_the_limit_leaves_the_open_group_on_its_code() {
        let mut assembler = TagBlockGroupAssembler::with_limits(4, 2);
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,1")))
            .unwrap();

        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-9-7", b"GPGGA,x")),
            Err(EnvelopeGroupError::TooManyLines {
                total: 9,
                max_lines: 2
            })
        );

        assert_eq!(assembler.take_discard(), None);
        complete(feed(&mut assembler, &tagged(b"g:2-2-7", b"GPGGA,2")));
    }

    // -----------------------------------------------------------------
    // Discards
    // -----------------------------------------------------------------

    #[test]
    fn a_new_first_line_replaces_the_open_group_on_its_code() {
        let cut_short = tagged(b"g:1-3-7,s:old", b"GPGGA,1");
        let mut assembler = TagBlockGroupAssembler::new();
        assembler.feed(&line(&cut_short)).unwrap();

        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-2-7,s:new", b"GPGGA,2")),
            Ok(Grouped::Held)
        );

        let record = assembler.take_discard().unwrap();
        assert_eq!(record.cause(), GroupDiscardCause::Replaced);
        assert_eq!(record.code(), 7);
        let held: Vec<Line<'_>> = record.lines().collect();
        assert_eq!(held, [line(&cut_short)]);
        assert_eq!(assembler.take_discard(), None);
        let group = complete(feed(&mut assembler, &tagged(b"g:2-2-7", b"GPGGA,3")));
        assert_eq!(group.source(), Some(b"new".as_slice()));
    }

    #[test]
    fn a_group_of_one_line_replaces_the_open_group_on_its_code() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler
            .feed(&line(&tagged(b"g:1-3-7", b"GPGGA,1")))
            .unwrap();

        let group = complete(feed(&mut assembler, &tagged(b"g:1-1-7", b"GPGGA,2")));

        assert_eq!(group.len(), 1);
        assert_eq!(
            assembler.take_discard().unwrap().cause(),
            GroupDiscardCause::Replaced
        );
        assert_eq!(assembler.open_groups(), 0);
    }

    #[test]
    fn the_oldest_open_group_is_evicted_when_every_slot_is_full() {
        let oldest = tagged(b"g:1-2-1", b"GPGGA,1");
        let mut assembler = TagBlockGroupAssembler::with_limits(2, 16);
        assembler.feed(&line(&oldest)).unwrap();
        assembler
            .feed(&line(&tagged(b"g:1-2-2", b"GPGGA,2")))
            .unwrap();
        assert_eq!(assembler.take_discard(), None);

        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-2-3", b"GPGGA,3")),
            Ok(Grouped::Held)
        );

        let record = assembler.take_discard().unwrap();
        assert_eq!(record.cause(), GroupDiscardCause::Evicted);
        assert_eq!(record.code(), 1);
        let held: Vec<Line<'_>> = record.lines().collect();
        assert_eq!(held, [line(&oldest)]);
        assert_eq!(assembler.take_discard(), None);
        assert_eq!(assembler.open_groups(), 2);
        // The two that stayed complete.
        complete(feed(&mut assembler, &tagged(b"g:2-2-2", b"GPGGA,4")));
        complete(feed(&mut assembler, &tagged(b"g:2-2-3", b"GPGGA,5")));
    }

    #[test]
    fn a_group_of_one_line_takes_no_slot_and_evicts_nothing() {
        let mut assembler = TagBlockGroupAssembler::with_limits(1, 16);
        assembler
            .feed(&line(&tagged(b"g:1-2-1", b"GPGGA,1")))
            .unwrap();

        complete(feed(&mut assembler, &tagged(b"g:1-1-2", b"GPGGA,2")));

        assert_eq!(assembler.take_discard(), None);
        assert_eq!(assembler.open_groups(), 1);
    }

    #[test]
    fn a_replacement_frees_the_slot_it_takes_and_evicts_nothing() {
        let mut assembler = TagBlockGroupAssembler::with_limits(2, 16);
        assembler
            .feed(&line(&tagged(b"g:1-2-1", b"GPGGA,1")))
            .unwrap();
        assembler
            .feed(&line(&tagged(b"g:1-2-2", b"GPGGA,2")))
            .unwrap();

        assembler
            .feed(&line(&tagged(b"g:1-2-2", b"GPGGA,3")))
            .unwrap();

        let causes: Vec<GroupDiscardCause> = discards(&mut assembler)
            .iter()
            .map(DiscardedGroup::cause)
            .collect();
        assert_eq!(causes, [GroupDiscardCause::Replaced]);
        assert_eq!(assembler.open_groups(), 2);
    }

    #[test]
    fn evictions_take_the_groups_in_the_order_they_opened() {
        let mut assembler = TagBlockGroupAssembler::with_limits(3, 16);

        for code in [
            b"g:1-2-1".as_slice(),
            b"g:1-2-2",
            b"g:1-2-3",
            b"g:1-2-4",
            b"g:1-2-5",
            b"g:1-2-6",
        ] {
            assembler.feed(&line(&tagged(code, b"GPGGA,1"))).unwrap();
        }

        let evicted: Vec<u32> = discards(&mut assembler)
            .iter()
            .map(DiscardedGroup::code)
            .collect();
        assert_eq!(evicted, [1, 2, 3]);
    }

    #[test]
    fn the_oldest_is_still_evicted_after_an_older_group_completed_or_broke() {
        let mut assembler = TagBlockGroupAssembler::with_limits(3, 16);
        for code in [b"g:1-2-1".as_slice(), b"g:1-2-2", b"g:1-2-3"] {
            assembler.feed(&line(&tagged(code, b"GPGGA,1"))).unwrap();
        }
        // Group 1 completes; of the two left, group 2 is the older.
        complete(feed(&mut assembler, &tagged(b"g:2-2-1", b"GPGGA,2")));
        assembler
            .feed(&line(&tagged(b"g:1-2-4", b"GPGGA,3")))
            .unwrap();

        assembler
            .feed(&line(&tagged(b"g:1-2-5", b"GPGGA,4")))
            .unwrap();

        assert_eq!(assembler.take_discard().unwrap().code(), 2);

        // Group 3 breaks; of the two left, group 4 is the older.
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:2-9-3", b"GPGGA,5")),
            Err(EnvelopeGroupError::LineOutOfOrder)
        );
        assert_eq!(assembler.take_discard().unwrap().code(), 3);
        assembler
            .feed(&line(&tagged(b"g:1-2-6", b"GPGGA,6")))
            .unwrap();
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,7")))
            .unwrap();
        assert_eq!(assembler.take_discard().unwrap().code(), 4);
    }

    #[test]
    fn the_largest_limits_allocate_nothing_up_front() {
        let mut assembler = TagBlockGroupAssembler::with_limits(usize::MAX, u32::MAX);

        assert_eq!(assembler.max_open_groups(), usize::MAX);
        assert_eq!(assembler.max_lines(), u32::MAX);
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-4294967295-7", b"GPGGA,1")),
            Ok(Grouped::Held)
        );
    }

    #[test]
    fn limits_of_zero_are_treated_as_one() {
        let mut assembler = TagBlockGroupAssembler::with_limits(0, 0);

        assert_eq!(assembler.max_open_groups(), 1);
        assert_eq!(assembler.max_lines(), 1);
        complete(feed(&mut assembler, &tagged(b"g:1-1-7", b"GPGGA,1")));
    }

    #[test]
    fn a_new_assembler_has_the_default_limits_and_no_timeout() {
        let assembler = TagBlockGroupAssembler::default();

        assert_eq!(assembler.max_open_groups(), DEFAULT_MAX_OPEN_GROUPS);
        assert_eq!(assembler.max_lines(), DEFAULT_MAX_GROUP_LINES);
        assert_eq!(assembler.timeout_ms(), None);
        assert_eq!((DEFAULT_MAX_OPEN_GROUPS, DEFAULT_MAX_GROUP_LINES), (16, 16));
    }

    #[test]
    fn a_discard_cause_displays_as_its_glossary_word() {
        let shown: Vec<alloc::string::String> = [
            GroupDiscardCause::Replaced,
            GroupDiscardCause::TimedOut,
            GroupDiscardCause::Evicted,
            GroupDiscardCause::OutOfOrder,
        ]
        .iter()
        .map(alloc::string::ToString::to_string)
        .collect();

        assert_eq!(shown, ["replaced", "timed out", "evicted", "out of order"]);
    }

    // -----------------------------------------------------------------
    // The clock
    // -----------------------------------------------------------------

    #[test]
    fn a_tick_past_the_age_limit_discards_the_open_group() {
        let first = tagged(b"g:1-2-7", b"GPGGA,1");
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(4, 16, 1_000);
        assert_eq!(assembler.timeout_ms(), Some(1_000));
        assembler.tick(10_000);
        assembler.feed(&line(&first)).unwrap();

        // At the limit the group stays; past it, it goes.
        assembler.tick(11_000);
        assert_eq!(assembler.take_discard(), None);
        assembler.tick(11_001);

        let record = assembler.take_discard().unwrap();
        assert_eq!(record.cause(), GroupDiscardCause::TimedOut);
        assert_eq!(record.code(), 7);
        let held: Vec<Line<'_>> = record.lines().collect();
        assert_eq!(held, [line(&first)]);
        assert_eq!(assembler.open_groups(), 0);
        // Its last line now finds no group open.
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:2-2-7", b"GPGGA,2")),
            Err(EnvelopeGroupError::LineOutOfOrder)
        );
    }

    #[test]
    fn a_held_line_refreshes_the_age_of_its_group() {
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(4, 16, 1_000);
        assembler.tick(10_000);
        assembler
            .feed(&line(&tagged(b"g:1-3-7", b"GPGGA,1")))
            .unwrap();
        assembler.tick(10_900);
        assembler
            .feed(&line(&tagged(b"g:2-3-7", b"GPGGA,2")))
            .unwrap();

        // 1 100 ms after the first line, 200 ms after the second.
        assembler.tick(11_100);

        assert_eq!(assembler.take_discard(), None);
        complete(feed(&mut assembler, &tagged(b"g:3-3-7", b"GPGGA,3")));
    }

    #[test]
    fn a_group_opened_before_the_first_tick_has_no_stamp_and_does_not_time_out() {
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(4, 16, 1_000);
        assembler
            .feed(&line(&tagged(b"g:1-3-7", b"GPGGA,1")))
            .unwrap();

        assembler.tick(1_000_000);
        assembler.tick(9_000_000);

        assert_eq!(assembler.take_discard(), None);
        assert_eq!(assembler.open_groups(), 1);
    }

    #[test]
    fn a_line_fed_after_a_tick_stamps_a_group_opened_before_the_first_one() {
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(4, 16, 1_000);
        assembler
            .feed(&line(&tagged(b"g:1-3-7", b"GPGGA,1")))
            .unwrap();
        assembler.tick(10_000);
        assembler
            .feed(&line(&tagged(b"g:2-3-7", b"GPGGA,2")))
            .unwrap();

        assembler.tick(11_001);

        let record = assembler.take_discard().unwrap();
        assert_eq!(record.cause(), GroupDiscardCause::TimedOut);
        assert_eq!(record.len(), 2);
    }

    #[test]
    fn a_tick_discards_in_the_order_the_groups_opened_and_keeps_that_order() {
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(3, 16, 1_000);
        assembler.tick(0);
        assembler
            .feed(&line(&tagged(b"g:1-2-1", b"GPGGA,1")))
            .unwrap();
        assembler
            .feed(&line(&tagged(b"g:1-2-2", b"GPGGA,2")))
            .unwrap();
        assembler.tick(600);
        assembler
            .feed(&line(&tagged(b"g:1-2-3", b"GPGGA,3")))
            .unwrap();

        // Groups 1 and 2 are past the limit; group 3 is not.
        assembler.tick(1_100);

        let timed_out: Vec<u32> = discards(&mut assembler)
            .iter()
            .map(DiscardedGroup::code)
            .collect();
        assert_eq!(timed_out, [1, 2], "the oldest record is taken first");
        assert_eq!(assembler.open_groups(), 1);

        // The groups kept stay in the order they opened: with every slot
        // full again, the next one to open evicts group 3.
        for code in [b"g:1-2-4".as_slice(), b"g:1-2-5", b"g:1-2-6"] {
            assembler.feed(&line(&tagged(code, b"GPGGA,4"))).unwrap();
        }
        let evicted: Vec<u32> = discards(&mut assembler)
            .iter()
            .map(DiscardedGroup::code)
            .collect();
        assert_eq!(evicted, [3]);
    }

    #[test]
    fn the_age_limit_can_be_taken_away_and_set_again() {
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(4, 16, 1_000);
        assembler.tick(0);
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,1")))
            .unwrap();

        assembler.set_timeout_ms(None);
        assembler.tick(5_000);

        assert_eq!(assembler.timeout_ms(), None);
        assert_eq!(assembler.take_discard(), None);
        assert_eq!(assembler.open_groups(), 1);
    }

    #[test]
    fn with_timeout_ms_takes_both_limits() {
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(1, 2, 1_000);

        assert_eq!(assembler.max_open_groups(), 1);
        assert_eq!(assembler.max_lines(), 2);
        assert_eq!(
            feed(&mut assembler, &tagged(b"g:1-3-7", b"GPGGA,1")),
            Err(EnvelopeGroupError::TooManyLines {
                total: 3,
                max_lines: 2
            })
        );
        assembler
            .feed(&line(&tagged(b"g:1-2-1", b"GPGGA,1")))
            .unwrap();
        assembler
            .feed(&line(&tagged(b"g:1-2-2", b"GPGGA,2")))
            .unwrap();
        assert_eq!(
            assembler.take_discard().unwrap().cause(),
            GroupDiscardCause::Evicted
        );
    }

    #[test]
    fn nothing_times_out_without_an_age_limit() {
        let mut assembler = TagBlockGroupAssembler::new();
        assembler.tick(0);
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,1")))
            .unwrap();

        assembler.tick(u64::MAX);

        assert_eq!(assembler.take_discard(), None);

        // A limit set later applies to the stamp the group already has.
        assembler.set_timeout_ms(Some(1_000));
        assembler.tick(u64::MAX);
        assert_eq!(
            assembler.take_discard().unwrap().cause(),
            GroupDiscardCause::TimedOut
        );
    }

    #[test]
    fn a_clock_that_runs_backwards_discards_nothing() {
        let mut assembler = TagBlockGroupAssembler::with_timeout_ms(4, 16, 1_000);
        assembler.tick(10_000);
        assembler
            .feed(&line(&tagged(b"g:1-2-7", b"GPGGA,1")))
            .unwrap();

        assembler.tick(5);

        assert_eq!(assembler.take_discard(), None);
    }

    // -----------------------------------------------------------------
    // Accounting
    // -----------------------------------------------------------------

    #[test]
    fn every_line_fed_is_accounted_for() {
        // Complete groups, a replacement, a line out of order, an
        // eviction, an unreadable `g:`, ungrouped lines and a group left
        // open, through a real source.
        let stream = concat(&[
            &tagged(b"g:1-2-1,s:r1", b"GPGGA,1"),
            b"\r\n",
            &build_sentence(b"INHDT,99.0,T"),
            b"\r\n",
            &tagged(b"g:2-2-1", b"GPGGA,2"),
            b"\r\n",
            &closed_tag_block(b"g:1-3-2"),
            b"\r\n",
            &tagged(b"g:1-2-2", b"GPGGA,3"),
            b"\r\n",
            &tagged(b"g:1-3-3", b"GPGGA,4"),
            b"\r\n",
            &tagged(b"g:3-3-3", b"GPGGA,5"),
            b"\r\n",
            &tagged(b"g:1-2-4", b"GPGGA,6"),
            b"\r\n",
            &tagged(b"g:1-2-5", b"GPGGA,7"),
            b"\r\n",
            &tagged(b"g:9", b"GPGGA,8"),
            b"\r\n",
            &closed_tag_block(b"c:1"),
            b"\r\n",
            &tagged(b"g:1-1-6", b"GPGGA,9"),
            b"\r\n",
        ]);
        let mut source = Streaming::new();
        source.feed(&stream);
        let mut assembler = TagBlockGroupAssembler::with_limits(2, 16);
        let (mut fed, mut not_grouped, mut completed, mut errored, mut discarded) =
            (0_usize, 0_usize, 0_usize, 0_usize, 0_usize);

        while let Some(answer) = source.next_line() {
            let fed_line = answer.unwrap();
            fed += 1;
            match assembler.feed(&fed_line) {
                Ok(Grouped::NotGrouped) => not_grouped += 1,
                Ok(Grouped::Held) => {}
                Ok(Grouped::Complete(group)) => completed += group.lines().count(),
                Err(_) => errored += 1,
            }
            while let Some(record) = assembler.take_discard() {
                discarded += record.lines().count();
            }
            assert_eq!(
                fed,
                not_grouped + completed + errored + discarded + assembler.held_lines()
            );
        }

        assert_eq!(fed, 12);
        assert_eq!(
            (not_grouped, completed, errored, discarded),
            (2, 3, 2, 3),
            "ungrouped: the sentence and the lone run; complete: group 1 \
             and group 6; errors: line 3 of 3 and `g:9`; discarded: group \
             2 replaced, group 3 out of order, group 2 evicted"
        );
        assert_eq!(assembler.held_lines(), 2);
    }

    #[test]
    fn a_sentence_built_by_hand_is_held_by_its_raw_bytes() {
        // `RawSentence::new` checks nothing. The assembler holds the
        // bytes of `raw`, and a line reads back only when they parse.
        let run = closed_tag_block(b"g:1-1-7");
        let mut unparsable = RawSentence::new(b"not a sentence", b'$', None, "PX", Vec::new());
        unparsable.tag_blocks = TagBlocks::parse(&run).unwrap();
        let mut assembler = TagBlockGroupAssembler::new();

        let group = complete(assembler.feed(&Line::Sentence(unparsable)));

        assert_eq!(group.len(), 1);
        assert_eq!(group.lines().count(), 0);
    }

    #[test]
    fn a_sentence_built_by_hand_with_no_checksum_reads_back_as_one_with_none() {
        // The assembler has no checksum policy. A `raw` with no `*` is a
        // sentence with no checksum, whatever `checksum_ok` says.
        let run = closed_tag_block(b"g:1-1-7");
        let mut built = RawSentence::new(
            b"$GPGGA,1",
            b'$',
            Some(*b"GP"),
            "GGA",
            Vec::from([b"1".as_slice()]),
        );
        built.tag_blocks = TagBlocks::parse(&run).unwrap();
        assert!(built.checksum_ok);
        let mut assembler = TagBlockGroupAssembler::new();

        let group = complete(assembler.feed(&Line::Sentence(built)));

        let lines: Vec<Line<'_>> = group.lines().collect();
        let [Line::Sentence(read_back)] = lines.as_slice() else {
            panic!("not one sentence: {lines:?}");
        };
        assert_eq!(read_back.raw, b"$GPGGA,1");
        assert!(!read_back.checksum_ok);
    }

    #[test]
    fn a_sentence_built_by_hand_with_a_line_end_and_no_checksum_does_not_read_back() {
        // No source yields a sentence with no checksum that runs past a
        // line end, so these bytes are not one.
        let run = closed_tag_block(b"g:1-1-7");
        let mut two_lines = RawSentence::new(
            b"$GPGGA,1\r\n$GPGLL,2",
            b'$',
            Some(*b"GP"),
            "GGA",
            Vec::from([b"1".as_slice()]),
        );
        two_lines.tag_blocks = TagBlocks::parse(&run).unwrap();
        let mut assembler = TagBlockGroupAssembler::new();

        let group = complete(assembler.feed(&Line::Sentence(two_lines)));

        assert_eq!(group.len(), 1);
        assert_eq!(group.lines().count(), 0);
    }
}
