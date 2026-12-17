# Changelog

All notable changes to `marlin-nmea-envelope` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `ChecksumPolicy`, the checksum policy of a source, set with
  `with_checksum_policy` on `OneShot`, `Streaming` and `Parser`. A
  source built with `ChecksumPolicy::Optional` yields a sentence that
  has no checksum, which was `MissingChecksumDelimiter`: its
  `RawSentence::checksum_ok` is `false`, and its `raw` ends at its last
  byte. Such a sentence ends at a line end, and in one-shot at the end
  of the frame too. In streaming it is yielded when the line end
  arrives, and a `$`, `!` or `\` that arrives first is still
  `MissingChecksumDelimiter`. A checksum that is there must match
  under either policy, `*00` as any other, and a `*` must be followed
  by two hex digits. `ChecksumPolicy::Required` is the default and
  answers as every source did; `parse` and `parse_line` take no policy
  and require the checksum. A `TagBlockGroup` gives back a sentence
  that was fed to its assembler with no checksum (ADR-0023).
- `LineSource`, a trait with the one method `next_line`, implemented by
  `OneShot`, `Streaming` and `Parser`: what code that is generic over
  the source bounds on to pull lines, the lone TAG block runs among
  them. It has `SentenceSource` as its supertrait, which is unchanged,
  and its method calls the inherent `next_line`, so a caller that holds
  a concrete source needs no import of it.
- `OneShot` and `Streaming` have `feed` and `next_sentence` as inherent
  methods, as `Parser` has and as `next_line` already was on all three.
  A caller that holds a concrete source feeds and pulls it with no
  import of `SentenceSource`; the trait methods call the inherent ones
  and answer the same. A `use` of the trait that only served those
  calls is now an `unused_imports` warning, which fails a build under
  `-D warnings` until the import is removed. Code that is generic over
  the source is unchanged. See
  [`docs/migration-0.4.md`](../../docs/migration-0.4.md).
- `Streaming::clear()` drops every buffered byte, keeping the
  allocation. A caller that feeds one
  datagram at a time pulls every sentence and then clears, so a
  truncated datagram never joins the bytes of the next one. It returns
  the number of unconsumed bytes it dropped. When every sentence was
  pulled first and the count is above zero, the datagram ended inside
  a sentence or a TAG block, or with TAG blocks that had neither a
  sentence nor a line end after them, which are counted whole.
- `TagBlock`, one TAG block: `content` (the bytes that
  `RawSentence::tag_block` used to be), `checksum_ok` (whether the TAG
  block's own `*hh` matched), and readers that parse on request:
  `source()` for `s:`, `unix_time()` for `c:`, and `fields()` for every
  `(code, value)` pair. `unix_time()` is `None` unless the value is
  whole digits: a `c:` with a decimal fraction is read through
  `fields()`. `source()` and `unix_time()` read the last `s:` and `c:`
  of a TAG block that gives one more than once, as IEC 61162-450
  (edition 1.1, 7.2.3.1) rules for a code that expects one value;
  `fields()` yields them all.
- `TagBlocks`, a TAG block run: every TAG block that stood directly
  before a sentence, in the order sent, or a run with no sentence after
  it. `iter()` walks it from either end, with `first()`, `last()`,
  `len()` and `is_empty()`; `as_bytes()` is the run as sent, with every
  `*hh`, and `TagBlocks::parse` reads a run from such bytes. Each
  `TagBlock` has its own `checksum_ok`, and `checksums_ok()` says
  whether all matched, which is the test NMEA 0183 4.10 (7.5) puts on a
  line. `fields()`, `source()` and `unix_time()` read across the run:
  the last `s:` and `c:` of it, as sent. A relay adds its TAG block
  last, so on a relayed sentence `source()` is the relay's and the
  receiver that heard the message is `first()`'s. Nothing is allocated.
- `TagBlockGroupAssembler` assembles TAG block groups, the lines that
  NMEA 0183 4.10 (7.7) links with a `g:` field. The caller feeds it
  every `Line` a source yields, and `feed` answers `Grouped::NotGrouped`
  for a line with no `g:` (nothing is copied), `Grouped::Held` for a
  line of a group that waits for more, and
  `Grouped::Complete(TagBlockGroup)` for the last line of a group. A
  `TagBlockGroup` gives its `code()` and its `lines()`, each a `Line`
  as the source yielded it, and reads `fields()`, `source()`,
  `unix_time()` and `checksums_ok()` across every TAG block of every
  line, the last occurrence winning: the second fragment of a grouped
  AIS message has the `s:` and the `c:` that were sent on the first
  line. A group may hold lone TAG block runs.
  - The lines of a group arrive in order. A first line on a group code
    that is open replaces that group. A line that is not the next
    number, or gives another total, or finds no group open on its code,
    is `EnvelopeGroupError::LineOutOfOrder`, and an open group on the
    code is discarded. An unreadable `g:` is
    `EnvelopeGroupError::InvalidGrouping`.
  - Two limits are set at construction: `DEFAULT_MAX_OPEN_GROUPS` (16)
    open groups, the oldest evicted when a new one opens with every
    slot full, and `DEFAULT_MAX_GROUP_LINES` (16) lines in one group, a
    first line with a larger total being
    `EnvelopeGroupError::TooManyLines`, a variant that is
    `#[non_exhaustive]` itself. `tick(now_ms)` advances the
    clock and discards open groups older than the age limit, when one
    is set with `with_timeout_ms` or `set_timeout_ms`.
  - Every discarded group is a `DiscardedGroup` from `take_discard()`,
    with its `cause()` (a `GroupDiscardCause`: `Replaced`, `TimedOut`,
    `Evicted`, `OutOfOrder`), its `code()` and the `lines()` it held.
    The queue has no limit: drain it after every `feed` and every
    `tick`. Every line fed is then accounted for: not grouped, in a
    complete group, an error, in a discard record, or still held, which
    `held_lines()` counts.
  - A TAG block checksum that mismatched rejects nothing here either
    (ADR-0006). One assembler takes the lines of one sender, since a
    group is known by its group code alone (ADR-0019).
- `Grouping` and `grouping()` on `TagBlock` and `TagBlocks`: the value
  of a `g:` field, which NMEA 0183 4.10 (7.9.3) writes as
  `g:<line>-<total>-<code>`, as the line number, the total and the
  group code of a TAG block group. The last `g:` of a TAG block or of
  a run is the one read, wherever it stands, and the code is read as a
  number: `05649` is 5649, and a sender's 0 is accepted. `grouping()`
  is `Ok(None)` without a `g:` field, and
  `Err(EnvelopeGroupError::InvalidGrouping)` when the field is not
  three whole numbers that fit a `u32` with the line number from 1 to
  the total. A code is matched as sent, so `G:` is another field.
  `EnvelopeGroupError` is a new error type, apart from
  `EnvelopeError`: no parser returns it, and a line with such a field
  is yielded as before.
- `Line`, `parse_line`, and `next_line` on `OneShot`, `Streaming` and
  `Parser`: a line is a sentence or a lone TAG block run, one or more
  TAG blocks with no sentence after them, which NMEA 0183 4.10 (7.4.3)
  allows and a `g:` group may hold. `next_line` yields what
  `next_sentence` yields, with the lone runs between the sentences in
  the order sent; `next_sentence` and `parse` still yield sentences
  only, and the content of a lone run was lost to them. `Streaming`
  takes a run for lone once a line end follows it; for `OneShot` it is a
  frame of well-formed TAG blocks only. A lone run is not attached to
  the sentence after it, and a source does not assemble the lines of a
  group: `TagBlockGroupAssembler` does. `Line::tag_blocks()` is the
  TAG block run of a line of either kind. `Line` is
  `#[non_exhaustive]`.
- `parse` and `OneShot` accept a sentence that several TAG blocks
  precede. NMEA 0183 4.10 allows several TAG blocks before one
  sentence. `OneShot` answered `MalformedTagBlock` for it and `parse`
  `MissingStartDelimiter`. A malformed TAG block among them is
  `MalformedTagBlock`, as it was in `OneShot`.
- `OneShot` yields `None` for a frame that holds two or more well-formed
  TAG blocks and no sentence, where it yielded `MalformedTagBlock`.
  NMEA 0183 4.10 allows TAG blocks with no sentence after them.
- `RawSentence::new` builds a sentence from its parts, for a caller
  that holds an owned copy of one and hands it to a decoder. It takes
  `raw`, `start_delimiter`, `talker`, `sentence_type` and `fields`,
  checks none of them, and leaves `tag_blocks` empty and `checksum_ok`
  at `true`. The run of such a copy is read again from its bytes with
  `TagBlocks::parse`.

### Changed (BREAKING)

Migration guide: [`docs/migration-0.4.md`](../../docs/migration-0.4.md).

- `RawSentence::tag_blocks`, a `TagBlocks<'a>`, replaces
  `RawSentence::tag_block`, an `Option<&'a [u8]>`. It holds every TAG
  block that stood directly before the sentence, where 0.3 kept the
  last and skipped the others; it is empty for a sentence that had
  none. The bytes `tag_block` held are the `content` of
  `tag_blocks.last()`. A sentence whose TAG block checksum mismatches
  is still accepted (ADR-0006), and `TagBlock::checksum_ok` now says
  so, for each TAG block of the run; the checksum is computed with or
  without the `tracing` feature. Two sentences are equal when their
  runs were sent as the same bytes, the `*hh` digits included.

- `Streaming` no longer lets a sentence or its TAG block cross a line
  end. A CR, LF, `$`, `!` or `\` that arrives before the TAG block
  closes, before the sentence's `*`, or in place of a checksum digit ends
  the attempt, and scanning resumes at that byte. Each abandoned attempt
  yields one error: `MalformedTagBlock`, `MissingChecksumDelimiter` or
  `InvalidChecksumDigits`. A closed TAG block with no sentence directly
  after it yields `MalformedTagBlock` when it is malformed itself, or
  when junk follows it; it was skipped without an error. Well-formed
  TAG blocks that close before a line end are skipped by
  `next_sentence`, as in 0.3: NMEA 0183 4.10 allows TAG blocks with no
  sentence after them, and several TAG blocks before one sentence. Such
  a sentence is yielded with all of them, where 0.3 yielded it with the
  last. After a malformed TAG block that another TAG block follows, the
  sentence is yielded with the TAG blocks that stood after the fault; a
  malformed one directly before the sentence still costs the sentence.

- `OneShot` ends the frame at the pull (ADR-0012). `next_sentence`
  answers for the bytes fed since its last answer and releases them. A
  frame whose sentence or TAG block is unfinished, or that holds a
  malformed TAG block and nothing else, yields the error `parse` gives
  for the same bytes (`MissingChecksumDelimiter`,
  `InvalidChecksumDigits` or `MalformedTagBlock`). With at most one TAG
  block in the frame it yielded `None` and kept the bytes; with more,
  `MalformedTagBlock`. A caller that fed one frame in two parts with a
  pull between them no longer gets its sentence, or gets it without its
  TAG block when the pull fell between the two: each pull answers for
  the part fed before it, as a frame of its own. Pull once the frame is
  whole. Feeds made before a pull are joined into one frame, as before.

- `parse` returns `MalformedTagBlock` for a TAG block with something
  other than a sentence or another well-formed TAG block after it,
  where it returned `MissingStartDelimiter`. Well-formed TAG blocks
  with nothing after them are still `MissingStartDelimiter`.

- `OneShot` and `parse` answer a faulty sentence that several TAG
  blocks precede with that fault's own error, such as
  `ChecksumMismatch`. `OneShot` answered `MalformedTagBlock` for such a
  frame and `parse` `MissingStartDelimiter`.

- `Streaming` bounds the line, not its buffer (ADR-0024). The maximum
  buffer size is gone, and with it `Streaming::with_capacity`,
  `Parser::streaming_with_capacity`, `DEFAULT_MAX_BUFFER_SIZE` and
  `EnvelopeError::BufferOverflow`. `Streaming::feed` keeps every byte
  it is given. In 0.3 a feed that passed the maximum together with the
  unconsumed bytes dropped the oldest of them and queued the error: a
  capture of 709,858 bytes and 9,047 sentences, fed whole under the
  default 64 KiB, yielded 837 sentences and one `BufferOverflow`. It
  now yields all of them. What a stream yields no longer depends on how
  it is split into feeds.
  `Streaming::new().with_max_line_len(n)` sets the maximum line length,
  which is `DEFAULT_MAX_LINE_LEN`, 4096 bytes, unless set, and
  `Streaming::max_line_len()` returns it. A sentence or a TAG block
  run longer than the maximum yields
  `EnvelopeError::LineTooLong { max_line_len }`, whether or not the
  rest of it has arrived, and the source scans on. The variant is
  `#[non_exhaustive]`, so a pattern on it ends in `..`. The `Streaming`
  docs say how a line is counted and where scanning resumes, in the
  section "Maximum line length". Bytes that begin no sentence and no
  TAG block never raise it, however many they are; a flood of them fed
  before a pull was `BufferOverflow`.
  For a `Parser`, write
  `Parser::from(Streaming::new().with_max_line_len(n))`. A caller that
  set a buffer size to fit its reads drops the number: no feed is too
  large. A line longer than 4096 bytes, which 0.3 yielded under its
  default, is `LineTooLong` until the maximum is raised. A caller that
  feeds and never pulls holds all it has fed, where 0.3 held the
  maximum. See
  [`docs/migration-0.4.md`](../../docs/migration-0.4.md#streaming-bounds-the-line-not-the-buffer).
- `EnvelopeError::Truncated` is removed. `OneShot`, `Streaming` and
  `parse` never returned it, so a match arm that names it never ran.
  Code that names the variant no longer compiles: delete the arm.
- `RawSentence` is `#[non_exhaustive]` (ADR-0013), so a later version
  can add a field. Outside the crate a struct literal no longer
  compiles, with or without `..base`, and a pattern needs `..`; reading
  and assigning a field are unchanged. Build one with
  `RawSentence::new`. `TagBlock`, new in this release, is
  `#[non_exhaustive]` from the start. It is only returned, so it has no
  constructor.
- `EnvelopeError::ChecksumMismatch` is `#[non_exhaustive]` on the
  variant (ADR-0013), so a later version can add a field to it. Outside
  the crate a pattern that names its fields needs `..`, as in
  `ChecksumMismatch { expected, found, .. }`, and the variant can no
  longer be built: a test that compared a result with one uses
  `matches!`. A variant without named fields is unchanged.

### Changed

- `EnvelopeError::MalformedTagBlock` displays as "TAG block is
  malformed, unclosed, or has junk next to it", where it said "TAG block
  prefix is malformed".
- `EnvelopeError::TalkerTooShort` displays as "talker is shorter than 2
  bytes", where it said "talker ID is shorter than 2 bytes". The variant
  and what it is returned for are unchanged.

### Fixed

- A stream that started inside a TAG block yielded nothing and no error
  until the feed went without a TAG block for longer than the buffer
  holds, and the buffer overflowed: each closing backslash was paired
  with the next TAG block's opening one. It now yields one
  `MalformedTagBlock` for that TAG block and reads on from the byte
  after it, so the first sentence is yielded with the TAG blocks that
  stood after the cut one.
- A truncated sentence no longer takes the next one with it. The two
  were joined and both lost to one `ChecksumMismatch`; when the next
  sentence carried a TAG block, nothing more was yielded until the feed
  went without a TAG block for longer than the buffer holds, and the
  buffer overflowed.
- In `OneShot`, a frame with no whole sentence no longer costs the frame
  after it. A truncated sentence was joined to the next frame and both
  were lost to one error; an unclosed TAG block stopped every later
  frame until one carried a `\`; a frame of a terminator alone cost
  the next one as `MissingStartDelimiter`; and a frame that held
  one TAG block and no sentence passed it on to the next frame, whose
  sentence was yielded with it or lost to `MalformedTagBlock`. A blank
  frame and a frame of one well-formed TAG block yield `None` as before,
  and their bytes are now released.
- `Streaming::feed` queued a `BufferOverflow` when every byte it
  dropped had already been pulled past, so nothing was lost. A caller
  that pulled every sentence after each feed got the error on good
  input when its feeds were near half the maximum buffer size, such as
  32 KiB reads at the default 64 KiB. No feed raises an error now: the
  maximum bounds a line; see Changed.
- The crate docs and the README said there is no allocation on the
  sentence hot path. `RawSentence::fields` is a `Vec`, allocated for
  each sentence that has fields; the bytes of the sentence are borrowed.

## [0.3.0] - 2026-10-09

### Changed (BREAKING)

Migration guide: [`docs/migration-0.3.md`](../../docs/migration-0.3.md).

- `Error` is renamed `EnvelopeError`. Every public error type in the
  workspace now carries its crate's prefix (ADR-0010); the variants are
  unchanged, and `marlin_ais::AisError::Envelope` and
  `marlin_nmea_0183::Nmea0183Error::Envelope` wrap the new name.

## [0.2.0] - 2026-10-08

### Added

- `Parser` implements `SentenceSource`, so the typed parsers in
  `marlin-nmea-0183` and `marlin-ais` accept it wherever they accept
  `OneShot` or `Streaming`. This is now the one place in the workspace
  where the source mode is chosen at runtime (ADR-0005).
- `Parser::one_shot_with_capacity`, and `From<OneShot>` /
  `From<Streaming>` for `Parser`.

## [0.1.4] - 2026-07-07

No behavioral changes. Lockstep version bump with the workspace release that
adds HDG/TTM/TLL sentence decoders to `marlin-nmea-0183`.

## [0.1.3] - 2026-07-07

No behavioral changes. Lockstep version bump with the workspace release that
extends `marlin-klv` with a tag-registry inspection API. Dropped the stale
hardcoded `html_root_url` doc attribute (docs.rs sets the root automatically).

## [0.1.2] - 2026-07-06

Released alongside `marlin-nmea-0183 0.1.2`, `marlin-ais 0.1.2`, and the
new `marlin-klv 0.1.2`. No behavioral changes in this crate; the version
bump tracks the workspace release that adds `marlin-klv` (a MISB ST 0601
KLV encoder/decoder).

## [0.1.1] - 2026-05-08

Released alongside `marlin-nmea-0183 0.1.1` and `marlin-ais 0.1.1`. No
behavioral changes in this crate; the version bump tracks the workspace
release that adds RMC and GLL decoders to the sibling NMEA crate and
fixes a Type 24 Part A floor in the AIS crate.

## [0.1.0] - 2026-04-28

### Added

- Initial release of `marlin-nmea-envelope` — the sans-I/O framing layer
  for the Marlin suite. Verifies checksums, splits fields, locates
  sentence boundaries, and recognizes optional NMEA 4.10 TAG blocks
- `SentenceSource` trait with a generic associated type for zero-copy
  `RawSentence<'a>` borrows from caller buffers
- Two sources behind one shared nom parser core:
  - `OneShot` for datagram transports (UDP)
  - `Streaming` for byte-stream transports (TCP, serial)
- `Parser` runtime-dispatch enum that avoids `Box<dyn SentenceSource>`
- TAG block parsing with advisory-only checksum; the
  wrapped sentence still surfaces with its own checksum status
- Proprietary-sentence detection: `$P…` sets `talker = None` and packs
  the full address into `sentence_type`
- `pub fn parse(&[u8])` one-shot entry point for callers who do not need
  the `SentenceSource` machinery
- `#![no_std]` with `extern crate alloc`; no transitive `std` dependency
- `tracing` feature gate (off by default) for structured parse-error logs
- Full rustdoc and README
- Seven golden-file fixtures under `tests/fixtures/`
- `cargo-fuzz` target (`envelope`); 60-second smoke run reached 3.97 M
  executions with zero panics
