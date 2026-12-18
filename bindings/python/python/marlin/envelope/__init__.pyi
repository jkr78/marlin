"""Type stubs for marlin.envelope — raw NMEA sentence parsing."""

from __future__ import annotations

import builtins
from collections.abc import Iterator
from types import TracebackType
from typing import Literal, Union, final

from typing_extensions import Self, TypeAlias, disjoint_base

from .. import MarlinError

class EnvelopeError(MarlinError):
    """A line could not be framed as a sentence, or the checksum of its
    sentence did not verify. Raised by `parse`, `parse_line`,
    `OneShotParser`, `StreamingParser` and `Nmea0183Parser`. An
    `AisParser` raises an `AisError` with this as its cause.

    `variant` says why: `"missing_start_delimiter"` (the input does not
    begin with `$`, `!` or a TAG block; `parse` raises it for input with
    no sentence too, and `parse_line` for blank input; a streaming parser
    skips such bytes and never raises it), `"missing_checksum_delimiter"`
    (the sentence ends before its `*`; `ChecksumPolicy.OPTIONAL` says when
    a parser yields such a sentence), `"invalid_checksum_digits"` (what
    follows the `*` is not two hex digits), `"checksum_mismatch"` (the
    checksum sent is not the one computed from the sentence; the message
    gives both), `"invalid_utf8_in_sentence_type"` (the sentence type is
    not UTF-8), `"talker_too_short"` (the address of the sentence, what
    stands before its first comma, has fewer than two bytes),
    `"malformed_tag_block"` (a TAG block is malformed or unclosed, or
    something other than a sentence, a line end or another TAG block
    follows it; a line end after a TAG block must end the input, except
    in a streaming parser) or `"line_too_long"` (a line ran past the
    maximum line length, the `max_line_len` of a streaming parser; only a
    streaming parser raises it)."""

    variant: Literal[
        "missing_start_delimiter",
        "missing_checksum_delimiter",
        "invalid_checksum_digits",
        "checksum_mismatch",
        "invalid_utf8_in_sentence_type",
        "talker_too_short",
        "malformed_tag_block",
        "line_too_long",
    ]

class EnvelopeGroupError(MarlinError):
    """A line cannot join the TAG block group its `g:` field claims. Raised
    by `TagBlockGroupAssembler.feed`, and by `grouping()` on a `TagBlock`
    or a `TagBlocks`. Raised by `AisParser.next_tagged_message` and
    `AisParser.tagged(strict=True)` too, for a line of the feed, which is
    then not decoded. It is no `EnvelopeError`: no parser of
    `marlin.envelope` raises it.

    `variant` says why: `"invalid_grouping"` (the `g:` field is not three
    whole numbers below 2**32 joined by hyphens, with the line number from
    1 to the total), `"line_out_of_order"` (the line is not the one its
    group expects next, or it is not a first line and no group is open on
    its group code; a first line is never out of order) or
    `"too_many_lines"` (a first line gives a total above the assembler's
    `max_lines`, which is `max_group_lines` on an `AisParser`).

    `total` and `max_lines` are the total the line gave and the limit for
    `"too_many_lines"`, and `None` for the other two."""

    variant: Literal["invalid_grouping", "line_out_of_order", "too_many_lines"]
    total: int | None
    max_lines: int | None

@final
class ChecksumPolicy:
    """The checksum policy of a parser: what the parser demands of a
    sentence's checksum before it yields the sentence. Passed as the
    keyword argument `checksum` when a parser is built, and fixed for
    its life.

    `REQUIRED`, the default: a sentence must have a checksum. One with
    none raises `EnvelopeError` with the variant
    `"missing_checksum_delimiter"`.

    `OPTIONAL`: a sentence may have no checksum, as some devices send
    it. It is yielded with `checksum_ok` `False` and a `raw` that ends
    at its last byte. Such a sentence ends at a line end: a one-shot
    parser takes the first line of the frame, or all of a frame that
    has no line end, and a streaming parser yields the sentence when a
    CR or an LF arrives. In a stream, a `$`, `!` or backslash that
    arrives before the line end still raises
    `"missing_checksum_delimiter"`: a sentence with no checksum is not
    yielded when the next sentence follows it with no line end between
    them, or when the stream ends with no line end after it.

    Under both, a checksum that is there must match
    (`"checksum_mismatch"`), `*00` as any other, and a `*` must be
    followed by two hex digits (`"invalid_checksum_digits"`). The
    checksum of a TAG block rejects nothing under either: see
    `TagBlock.checksum_ok`.

    The variants named here are those of `EnvelopeError`. An `AisParser`
    raises an `AisError` whose cause is that `EnvelopeError`.

    The policy says what a parser yields. Lenient and strict iteration
    say what happens to a failure, and are chosen apart from it."""

    REQUIRED: ChecksumPolicy
    OPTIONAL: ChecksumPolicy
    def __int__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class Grouping:
    """The value of a `g:` field: where a line stands in its TAG block
    group. `line` is the number of the line within the group, counted from
    1, `total` is how many lines the group has, and `code` is the group
    code, which tells the group from the others of its sender. The code is
    read as a number: `05649` is 5649.

    `grouping()` on a `TagBlock` or a `TagBlocks` returns one. Two are equal
    when the three numbers are.
    """

    @property
    def line(self) -> int: ...
    @property
    def total(self) -> int: ...
    @property
    def code(self) -> int: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TagBlock:
    """One NMEA 4.10 TAG block, as a TAG block run yields it.

    `content` is what stands between the opening backslash and the `*` of
    the TAG block's checksum, and `checksum_ok` says whether that checksum
    matched. A mismatch never rejects the sentence, so a caller that wants
    to drop or count such sentences reads it. `source`, `unix_time` and
    `fields` are read from the content, whether or not the checksum matched.

    Two TAG blocks are equal when they have the same content and the same
    checksum status.
    """

    @property
    def content(self) -> bytes: ...
    @property
    def checksum_ok(self) -> bool: ...
    @property
    def source(self) -> bytes | None: ...
    @property
    def unix_time(self) -> int | None: ...
    @property
    def fields(self) -> tuple[tuple[bytes, bytes], ...]: ...
    def grouping(self) -> Grouping | None:
        """Where the line stands in its TAG block group: the last `g:` field
        of the TAG block, as a `Grouping`. `None` without a `g:` field. It
        is read wherever it stands in the TAG block, and whether or not the
        checksum matched. Raises `EnvelopeGroupError` when the last `g:`
        field does not read: an earlier one does not stand in for it."""
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TagBlocks:
    """A TAG block run: the TAG blocks that stood one after another before a
    sentence, or with no sentence after them, as `TagBlock` objects in the
    order sent. Empty for a sentence that had no TAG block.

    It has a length, takes an integer index (one below zero counts from the
    end), and can be iterated, reversed and searched with `in`. It takes no
    slice: `tuple(run)` gives a tuple.

    A process that relays a sentence adds its own TAG block after the ones
    that were there, so the first TAG block is the oldest and the last is
    the nearest hop. `source` and `unix_time` take the last `s:` and `c:` of
    the TAG block run. On a relayed sentence that source is the relay's; the
    receiver that heard the message is read from `run[0].source`.

    Two TAG block runs are equal when they were sent as the same bytes, the
    checksum digits of each TAG block included.
    """

    def __len__(self) -> int: ...
    def __getitem__(self, index: int, /) -> TagBlock: ...
    def __iter__(self) -> Iterator[TagBlock]: ...
    # `builtins.bytes`: inside this class the bare name is the property.
    @property
    def bytes(self) -> builtins.bytes: ...
    @property
    def source(self) -> builtins.bytes | None: ...
    @property
    def unix_time(self) -> int | None: ...
    @property
    def fields(self) -> tuple[tuple[builtins.bytes, builtins.bytes], ...]: ...
    @property
    def checksums_ok(self) -> bool: ...
    def grouping(self) -> Grouping | None:
        """Where the line stands in its TAG block group: the last `g:` field
        of the TAG block run, as a `Grouping`. `None` if no TAG block of it
        has one, as for a line that belongs to no group. A relay adds its
        TAG block last, so a `g:` it adds is the one read. Raises
        `EnvelopeGroupError` when the last `g:` field does not read: an
        earlier one does not stand in for it."""
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class RawSentence:
    @property
    def start_delimiter(self) -> bytes: ...
    @property
    def talker(self) -> bytes | None: ...
    @property
    def sentence_type(self) -> str: ...
    @property
    def fields(self) -> tuple[bytes, ...]: ...
    @property
    def tag_blocks(self) -> TagBlocks: ...
    @property
    def checksum_ok(self) -> bool: ...
    @property
    def raw(self) -> bytes: ...
    def as_dict(self) -> dict[str, object]: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# What `next_line()`, `lines()` and `parse_line()` yield: a sentence, or a
# lone TAG block run.
Line: TypeAlias = Union[RawSentence, TagBlocks]

@final
class OneShotParser:
    """The one-shot sentence source, for framed transports such as UDP
    datagrams. A frame is the bytes fed before a call to `next_sentence`,
    and holds one sentence.

    `checksum` is the checksum policy: `ChecksumPolicy.REQUIRED` unless
    given."""

    def __new__(cls, *, checksum: ChecksumPolicy = ...) -> OneShotParser: ...
    def feed(self, data: bytes) -> None: ...
    def next_sentence(self) -> RawSentence | None: ...
    def next_line(self) -> Line | None:
        """Answer for the frame fed since the last answer with the line it
        holds: its sentence, as `next_sentence` returns it, or a `TagBlocks`
        when the frame holds only well-formed TAG blocks, a lone TAG block
        run, for which `next_sentence` returns `None`. `None` when nothing
        was fed or the frame is blank. Raises `EnvelopeError` for any other
        frame. The frame is then released, and a lone TAG block run is not
        attached to the sentence of the next frame."""
    def lines(self, strict: bool = False) -> Iterator[Line]:
        """Iterate over the lines: each sentence, and each lone TAG block run
        as a `TagBlocks`. Lenient iteration, the default, skips a
        `MarlinError` and raises any other exception. Strict iteration
        (`strict=True`) raises the `MarlinError` too."""
    def __iter__(self) -> Iterator[RawSentence]: ...
    def iter(self, strict: bool = False) -> Iterator[RawSentence]:
        """Iterate over the sentences. Lenient iteration, the default and what
        `for sentence in parser` does, skips a `MarlinError` and raises any
        other exception. Strict iteration (`strict=True`) raises the
        `MarlinError` too."""
    def __enter__(self) -> OneShotParser: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_val: BaseException | None,
        exc_tb: TracebackType | None,
    ) -> Literal[False]: ...

@final
class StreamingParser:
    """The streaming sentence source: designed for byte-stream transports.

    `max_line_len`, keyword-only, is the maximum line length in bytes,
    4096 unless given. A line that runs past it is an `EnvelopeError`
    whose `variant` is `"line_too_long"`, and the parser scans on.
    `feed` keeps every byte it is given, so no feed is too large.

    `checksum` is the checksum policy: `ChecksumPolicy.REQUIRED` unless
    given."""

    def __new__(
        cls, *, max_line_len: int = 4096, checksum: ChecksumPolicy = ...
    ) -> StreamingParser: ...
    def feed(self, data: bytes) -> None: ...
    def clear(self) -> int: ...
    def next_sentence(self) -> RawSentence | None: ...
    def next_line(self) -> Line | None:
        """Pull the next line: a sentence, as `next_sentence` returns it, or
        a `TagBlocks` for a lone TAG block run, which `next_sentence` skips.
        The lines and the errors come in the order sent. A run is lone once
        a line end follows it; at the end of the buffer it waits for what
        follows. `None` when there is nothing to yield until more bytes are
        fed. A lone TAG block run is not attached to the sentence after it."""
    def lines(self, strict: bool = False) -> Iterator[Line]:
        """Iterate over the lines: each sentence, and each lone TAG block run
        as a `TagBlocks`. Lenient iteration, the default, skips a
        `MarlinError` and raises any other exception. Strict iteration
        (`strict=True`) raises the `MarlinError` too."""
    def __iter__(self) -> Iterator[RawSentence]: ...
    def iter(self, strict: bool = False) -> Iterator[RawSentence]:
        """Iterate over the sentences. Lenient iteration, the default and what
        `for sentence in parser` does, skips a `MarlinError` and raises any
        other exception. Strict iteration (`strict=True`) raises the
        `MarlinError` too."""
    def __enter__(self) -> StreamingParser: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_val: BaseException | None,
        exc_tb: TracebackType | None,
    ) -> Literal[False]: ...

def parse(data: bytes) -> RawSentence: ...
def parse_line(data: bytes) -> Line: ...
@final
class TagBlockGroup:
    """A complete TAG block group: its lines, in the order sent, and what
    their TAG blocks say when read as one sequence.

    `lines` is a tuple of the lines as the parser yielded them, each a
    `RawSentence` or a `TagBlocks`, and `len(group)` is how many there are,
    never 0. `code` is the group code. `source`, `unix_time`, `fields` and
    `checksums_ok` read every TAG block of every line in the order sent, the
    last `s:` and the last `c:` winning: a sender gives them once for the
    group, so a sentence of it whose own TAG block has `g:` alone reads them
    here.

    Two groups are equal when they have the same group code and the same
    lines, as sent.
    """

    def __len__(self) -> int: ...
    @property
    def code(self) -> int: ...
    @property
    def lines(self) -> tuple[Line, ...]: ...
    @property
    def source(self) -> bytes | None: ...
    @property
    def unix_time(self) -> int | None: ...
    @property
    def fields(self) -> tuple[tuple[bytes, bytes], ...]: ...
    @property
    def checksums_ok(self) -> bool: ...
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# The `cause` of a discard record, of `DiscardedGroup` here and of
# `marlin.ais.DiscardedPartial`: why the open group or the partial was
# discarded. A later version can add a string.
DiscardCause: TypeAlias = Literal["replaced", "timed_out", "evicted", "out_of_order"]

@final
class DiscardedGroup:
    """A discard record: the report of one open group, a TAG block group
    whose lines had not all arrived, that a `TagBlockGroupAssembler`
    gave up.

    `cause` says why: `"replaced"` (a new first line arrived on its group
    code), `"timed_out"` (it waited longer than the age limit for its
    next line), `"evicted"` (it was the oldest when a new group opened
    with every slot full) or `"out_of_order"` (a line arrived on its
    group code with a line number or a total it did not expect; a first
    line is never out of order, see `"replaced"`). A later version can
    add a string. `code` is its group code. `lines` is a tuple of the
    lines it held, in the order sent, and `len(record)` is how many,
    never 0; a line that was out of order is not among them, it raised
    its own `EnvelopeGroupError`.

    NMEA 0183 rules that no line of a group is used unless the whole
    group is. The lines are handed back all the same: a caller that
    follows the rule drops them.

    Two records are equal when they have the same cause, the same group
    code and the same lines, as sent."""

    def __len__(self) -> int: ...
    @property
    def cause(self) -> DiscardCause:
        """Why the open group was discarded: `"replaced"`, `"timed_out"`,
        `"evicted"` or `"out_of_order"`. A later version can add a string."""
    @property
    def code(self) -> int:
        """The group code of the open group."""
    @property
    def lines(self) -> tuple[Line, ...]:
        """The lines the open group held, in the order sent, each a
        `RawSentence` or a `TagBlocks`."""
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

# No `@final`: the three variant classes derive from it. `@disjoint_base`
# is what stubtest requires of a PyO3 base.
@disjoint_base
class Grouped:
    """What a `TagBlockGroupAssembler` answers for a fed line.

    Not instantiable. One of three variant classes: `Grouped.NotGrouped()`
    (the line has no `g:` field and belongs to no TAG block group),
    `Grouped.Held()` (the line is held in an open group that waits for more
    lines) or `Grouped.Complete(group)` (the line was the last of its group,
    a `TagBlockGroup`). Read an answer with `isinstance`, `match` on the
    variant class, or `kind`.
    """

    @property
    def kind(self) -> Literal["not_grouped", "held", "complete"]: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...

    @final
    class NotGrouped(Grouped):
        """The line has no `g:` field and belongs to no TAG block group."""

        __match_args__ = ()
        def __new__(cls) -> Self: ...
        @property
        def kind(self) -> Literal["not_grouped"]: ...

    @final
    class Held(Grouped):
        """The line is held in an open group that waits for more lines."""

        __match_args__ = ()
        def __new__(cls) -> Self: ...
        @property
        def kind(self) -> Literal["held"]: ...

    @final
    class Complete(Grouped):
        """The line was the last of its TAG block group; `group` is the
        complete `TagBlockGroup`."""

        __match_args__ = ("group",)
        def __new__(cls, group: TagBlockGroup) -> Self: ...
        @property
        def group(self) -> TagBlockGroup: ...
        @property
        def kind(self) -> Literal["complete"]: ...

@final
class TagBlockGroupAssembler:
    """Assembler of TAG block groups: the lines that NMEA 0183 4.10 links
    with a `g:` field.

    Feed it every line a parser yields, in the order sent. `feed` returns a
    `Grouped`: `Grouped.NotGrouped()` for a line with no `g:` field,
    `Grouped.Held()` for a line of a group that waits for more, and
    `Grouped.Complete(group)` for the last line of a group, with the group
    as one `TagBlockGroup`. The lines of a group arrive in order: the line
    numbered 1 opens the group and each later line is the next number with
    the same total.

    `feed` raises `EnvelopeGroupError` for a line that claims a group and
    cannot join it. An open group that is given up is reported apart from
    that, as a `DiscardedGroup` from `take_discard()`. Call it until it
    returns `None` after every `feed` and every `tick`: the records hold the
    lines of the groups they report and wait in a queue with no limit. Every
    line fed is then accounted for: answered as not grouped, in a complete
    group, an `EnvelopeGroupError`, in a discard record, or in an open
    group, which `held_lines` counts.

    The constructor takes its three arguments by keyword only.
    `max_open_groups` is how many groups may be open before the oldest is
    evicted, and `max_lines` how many lines one group may have. Each is 16
    unless given, and 0 is taken as 1. `timeout_ms` is the age limit in
    milliseconds past which `tick` discards an open group that waits for its
    next line; `None`, the default, means no group times out. The assembler
    reads no clock: `tick(now_ms)` is how time enters.

    A group is known by its group code alone, so one assembler takes the
    lines of one sender.
    """

    def __new__(
        cls,
        *,
        max_open_groups: int = 16,
        max_lines: int = 16,
        timeout_ms: int | None = None,
    ) -> TagBlockGroupAssembler: ...
    @property
    def max_open_groups(self) -> int: ...
    @property
    def max_lines(self) -> int: ...
    @property
    def timeout_ms(self) -> int | None: ...
    @timeout_ms.setter
    def timeout_ms(self, timeout_ms: int | None) -> None: ...
    @property
    def open_groups(self) -> int: ...
    @property
    def held_lines(self) -> int: ...
    def feed(self, line: Line) -> Grouped:
        """Feed one line, as a parser yielded it, and return the `Grouped`
        answer for it. A `RawSentence` is a sentence with its TAG block run,
        and a `TagBlocks` is taken as a lone TAG block run: feed the
        sentence, never its `tag_blocks`.

        Raises `EnvelopeGroupError` for a line that claims a TAG block group
        and cannot join it, `TypeError` for anything that is not a line, and
        `ValueError` for an empty `TagBlocks`, which is the TAG block run of
        a sentence that had none and no line.
        """
    def tick(self, now_ms: int) -> None:
        """Advance the clock to `now_ms`, in milliseconds of a clock the
        caller chooses, and discard every open group that waited longer than
        `timeout_ms` for its next line. Lines fed after this call are
        stamped with `now_ms`. A group opened before the first tick has no
        stamp and does not time out until a line joins it after a tick."""
    def take_discard(self) -> DiscardedGroup | None:
        """The oldest discard record not yet taken, or `None` when there is
        none. Call it until it returns `None` after every `feed` and every
        `tick`."""

__all__ = [
    "EnvelopeError",
    "EnvelopeGroupError",
    "Line",
    "ChecksumPolicy",
    "RawSentence",
    "TagBlock",
    "TagBlocks",
    "Grouping",
    "TagBlockGroup",
    "DiscardedGroup",
    "DiscardCause",
    "Grouped",
    "TagBlockGroupAssembler",
    "OneShotParser",
    "StreamingParser",
    "parse",
    "parse_line",
]
