from collections.abc import Callable
from typing import get_args

import pytest
from marlin import MarlinError
from marlin.dataclasses import RawSentence as RawSentenceMirror
from marlin.dataclasses import to_dataclass
from marlin.envelope import (
    DiscardCause,
    DiscardedGroup,
    EnvelopeError,
    EnvelopeGroupError,
    Grouped,
    Grouping,
    RawSentence,
    StreamingParser,
    TagBlockGroup,
    TagBlockGroupAssembler,
    TagBlocks,
    parse,
    parse_line,
)


def _xor(b: bytes) -> int:
    acc = 0
    for x in b:
        acc ^= x
    return acc


def _tag_block(tag: bytes) -> bytes:
    # A TAG block with a valid checksum and no sentence after it.
    return b"\\" + tag + b"*%02X\\" % _xor(tag)


def _tag_block_with_bad_checksum(tag: bytes) -> bytes:
    # Well-formed, with a checksum that does not match its content.
    return b"\\" + tag + b"*%02X\\" % (_xor(tag) ^ 0xFF)


def _sentence(body: bytes) -> bytes:
    return b"$" + body + b"*%02X" % _xor(body)


def _tagged(tag: bytes, body: bytes) -> bytes:
    return _tag_block(tag) + _sentence(body)


# ---------------------------------------------------------------------
# grouping() on a TAG block and on a TAG block run
# ---------------------------------------------------------------------


def test_grouping_reads_the_line_number_the_total_and_the_group_code() -> None:
    run = parse(_tagged(b"s:r1,g:2-3-05649", b"GPGGA,1")).tag_blocks

    grouping = run.grouping()

    assert isinstance(grouping, Grouping)
    assert (grouping.line, grouping.total, grouping.code) == (2, 3, 5649)
    assert run[0].grouping() == grouping
    assert hash(run[0].grouping()) == hash(grouping)
    assert repr(grouping) == "Grouping(line=2, total=3, code=5649)"


def test_grouping_is_none_without_a_g_field() -> None:
    tagged = parse(_tagged(b"s:r1,c:1577836800", b"GPGGA,1")).tag_blocks
    untagged = parse(_sentence(b"GPGGA,1")).tag_blocks

    assert tagged.grouping() is None
    assert tagged[0].grouping() is None
    assert untagged.grouping() is None


def test_grouping_reads_the_last_g_of_a_run() -> None:
    run = parse(_tag_block(b"g:1-2-7") + _tagged(b"g:1-4-9", b"GPGGA,1")).tag_blocks

    last = run.grouping()

    assert last is not None
    assert (last.total, last.code) == (4, 9)
    first = run[0].grouping()
    assert first is not None
    assert (first.total, first.code) == (2, 7)


@pytest.mark.parametrize(
    "tag",
    [b"g:1-2", b"g:0-2-7", b"g:3-2-7", b"g:1-2-x", b"g:1-2-4294967296"],
)
def test_grouping_raises_for_a_g_field_that_does_not_read(tag: bytes) -> None:
    run = parse(_tagged(tag, b"GPGGA,1")).tag_blocks

    for read in (run.grouping, run[0].grouping):
        with pytest.raises(EnvelopeGroupError) as raised:
            read()
        assert raised.value.variant == "invalid_grouping"


def test_a_sentence_with_an_unreadable_g_still_parses_and_lists_as_a_dict() -> None:
    sentence = parse(_tagged(b"g:broken", b"GPGGA,1"))

    tag_blocks = sentence.as_dict()["tag_blocks"]
    mirror = to_dataclass(sentence)

    assert isinstance(tag_blocks, list)
    assert tag_blocks[0]["content"] == b"g:broken"
    assert "grouping" not in tag_blocks[0]
    assert isinstance(mirror, RawSentenceMirror)
    assert mirror.tag_blocks[0].content == b"g:broken"
    assert not hasattr(mirror.tag_blocks[0], "grouping")


def test_the_group_error_is_a_marlin_error_and_no_envelope_error() -> None:
    assert issubclass(EnvelopeGroupError, MarlinError)
    assert not issubclass(EnvelopeGroupError, EnvelopeError)
    assert not issubclass(EnvelopeError, EnvelopeGroupError)


# ---------------------------------------------------------------------
# The three answers
# ---------------------------------------------------------------------


def test_a_line_with_no_g_field_is_not_grouped() -> None:
    assembler = TagBlockGroupAssembler()

    for line in (
        parse_line(_sentence(b"GPGGA,1")),
        parse_line(_tagged(b"s:r1", b"GPGGA,1")),
        parse_line(_tag_block(b"c:1577836800")),
    ):
        answer = assembler.feed(line)
        assert isinstance(answer, Grouped.NotGrouped)
        assert answer.kind == "not_grouped"

    assert assembler.open_groups == 0
    assert assembler.held_lines == 0
    assert assembler.take_discard() is None


def test_a_group_is_held_until_its_last_line_and_then_returned_whole() -> None:
    first = parse_line(_tagged(b"g:1-2-7,s:r1,c:1577836800", b"AIVDM,2,1,3,A,x,0"))
    second = parse_line(_tagged(b"g:2-2-7", b"AIVDM,2,2,3,A,y,2"))
    assembler = TagBlockGroupAssembler()

    held = assembler.feed(first)
    assert isinstance(held, Grouped.Held)
    assert held.kind == "held"
    assert (assembler.open_groups, assembler.held_lines) == (1, 1)
    answer = assembler.feed(second)

    assert isinstance(answer, Grouped.Complete)
    assert answer.kind == "complete"
    group = answer.group
    assert isinstance(group, TagBlockGroup)
    assert group.code == 7
    assert len(group) == 2
    assert group.lines == (first, second)
    assert group.source == b"r1"
    assert group.unix_time == 1577836800
    assert group.checksums_ok is True
    assert group.fields == (
        (b"g", b"1-2-7"),
        (b"s", b"r1"),
        (b"c", b"1577836800"),
        (b"g", b"2-2-7"),
    )
    assert (assembler.open_groups, assembler.held_lines) == (0, 0)


def test_the_answers_match_by_class_and_compare_by_what_they_hold() -> None:
    assembler = TagBlockGroupAssembler()
    answers = [
        assembler.feed(parse_line(_sentence(b"GPGGA,1"))),
        assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,1"))),
        assembler.feed(parse_line(_tagged(b"g:2-2-7", b"GPGGA,2"))),
    ]

    kinds = []
    for answer in answers:
        match answer:
            case Grouped.NotGrouped():
                kinds.append("not grouped")
            case Grouped.Held():
                kinds.append("held")
            case Grouped.Complete(group):
                kinds.append(f"complete, {len(group)} lines")

    assert kinds == ["not grouped", "held", "complete, 2 lines"]
    not_grouped, held, complete = answers
    assert isinstance(complete, Grouped.Complete)
    assert not_grouped == Grouped.NotGrouped()
    assert held == Grouped.Held()
    assert not_grouped != held
    assert complete == Grouped.Complete(complete.group)
    assert complete != held
    # Equal answers hash alike, so an answer can key a dict or join a set.
    assert hash(not_grouped) == hash(Grouped.NotGrouped())
    assert hash(complete) == hash(Grouped.Complete(complete.group))
    assert len({not_grouped, held, complete, Grouped.Held()}) == 3
    assert repr(not_grouped) == "Grouped.NotGrouped()"
    assert repr(held) == "Grouped.Held()"
    assert repr(complete) == "Grouped.Complete(TagBlockGroup(code=7, 2 lines))"
    assert repr(complete.group) == "TagBlockGroup(code=7, 2 lines)"


def test_a_group_may_hold_lone_tag_block_runs() -> None:
    first = parse_line(_tag_block(b"g:1-2-1234,s:r3669961,c:1120959341"))
    second = parse_line(_tagged(b"g:2-2-1234", b"AIVDM,1,1,,A,x,0"))
    assembler = TagBlockGroupAssembler()

    assembler.feed(first)
    answer = assembler.feed(second)

    assert isinstance(answer, Grouped.Complete)
    assert isinstance(answer.group.lines[0], TagBlocks)
    assert isinstance(answer.group.lines[1], RawSentence)
    assert answer.group.lines == (first, second)
    assert answer.group.source == b"r3669961"


def test_a_group_of_one_line_is_complete_at_once() -> None:
    assembler = TagBlockGroupAssembler()

    answer = assembler.feed(parse_line(_tagged(b"g:1-1-7", b"GPGGA,1")))

    assert isinstance(answer, Grouped.Complete)
    assert len(answer.group) == 1


def test_a_mismatched_tag_block_checksum_is_reported_and_rejects_nothing() -> None:
    assembler = TagBlockGroupAssembler()
    assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,1")))

    answer = assembler.feed(
        parse_line(_tag_block_with_bad_checksum(b"g:2-2-7") + _sentence(b"GPGGA,2"))
    )

    assert isinstance(answer, Grouped.Complete)
    assert answer.group.checksums_ok is False


def test_feed_takes_a_line_and_nothing_else() -> None:
    assembler = TagBlockGroupAssembler()
    lone_run = parse_line(_tag_block(b"g:1-1-7"))
    assert isinstance(lone_run, TagBlocks)

    for not_a_line in (b"\\g:1-1-7*00\\", lone_run[0], None):
        with pytest.raises(TypeError, match="feed takes a line: a RawSentence or a TagBlocks"):
            assembler.feed(not_a_line)  # type: ignore[arg-type]

    assert assembler.open_groups == 0


def test_feed_raises_for_the_empty_run_of_a_sentence_that_had_no_tag_block() -> None:
    # `sentence.tag_blocks` is no line. An empty one shows the mistake at
    # once; one with TAG blocks is taken as a lone TAG block run.
    assembler = TagBlockGroupAssembler()
    empty_run = parse(_sentence(b"GPGGA,1")).tag_blocks

    with pytest.raises(ValueError, match="an empty TagBlocks is none"):
        assembler.feed(empty_run)

    assert assembler.open_groups == 0


# ---------------------------------------------------------------------
# Errors for the fed line
# ---------------------------------------------------------------------


def test_an_unreadable_g_field_raises_and_touches_no_group() -> None:
    assembler = TagBlockGroupAssembler()
    assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,1")))

    with pytest.raises(EnvelopeGroupError) as raised:
        assembler.feed(parse_line(_tagged(b"g:2-1-7", b"GPGGA,2")))

    assert raised.value.variant == "invalid_grouping"
    assert (raised.value.total, raised.value.max_lines) == (None, None)
    assert assembler.held_lines == 1
    assert assembler.take_discard() is None


def test_a_line_out_of_order_raises_and_its_group_is_discarded() -> None:
    first = parse_line(_tagged(b"g:1-3-7,s:r1", b"GPGGA,1"))
    assembler = TagBlockGroupAssembler()
    assembler.feed(first)

    with pytest.raises(EnvelopeGroupError) as raised:
        assembler.feed(parse_line(_tagged(b"g:3-3-7", b"GPGGA,3")))

    assert raised.value.variant == "line_out_of_order"
    assert (raised.value.total, raised.value.max_lines) == (None, None)
    record = assembler.take_discard()
    assert isinstance(record, DiscardedGroup)
    assert record.cause == "out_of_order"
    assert record.code == 7
    assert len(record) == 1
    assert record.lines == (first,)
    assert repr(record) == "DiscardedGroup(cause='out_of_order', code=7, 1 line)"
    assert assembler.take_discard() is None
    assert assembler.open_groups == 0


def test_a_later_line_with_no_open_group_raises_and_discards_nothing() -> None:
    assembler = TagBlockGroupAssembler()

    with pytest.raises(EnvelopeGroupError) as raised:
        assembler.feed(parse_line(_tagged(b"g:2-2-7", b"GPGGA,2")))

    assert raised.value.variant == "line_out_of_order"
    assert assembler.take_discard() is None


def test_a_total_above_the_limit_raises_with_the_total_and_the_limit() -> None:
    assembler = TagBlockGroupAssembler(max_lines=2)

    with pytest.raises(EnvelopeGroupError) as raised:
        assembler.feed(parse_line(_tagged(b"g:1-3-7", b"GPGGA,1")))

    assert raised.value.variant == "too_many_lines"
    assert (raised.value.total, raised.value.max_lines) == (3, 2)
    assert assembler.open_groups == 0


# ---------------------------------------------------------------------
# Discards, limits and the clock
# ---------------------------------------------------------------------


def test_a_new_first_line_replaces_the_open_group_on_its_code() -> None:
    cut_short = parse_line(_tagged(b"g:1-3-7,s:old", b"GPGGA,1"))
    assembler = TagBlockGroupAssembler()
    assembler.feed(cut_short)

    answer = assembler.feed(parse_line(_tagged(b"g:1-2-7,s:new", b"GPGGA,2")))

    assert isinstance(answer, Grouped.Held)
    record = assembler.take_discard()
    assert record is not None
    assert (record.cause, record.code, record.lines) == ("replaced", 7, (cut_short,))


def test_the_oldest_open_group_is_evicted_when_every_slot_is_full() -> None:
    oldest = parse_line(_tagged(b"g:1-2-1", b"GPGGA,1"))
    assembler = TagBlockGroupAssembler(max_open_groups=2)
    assembler.feed(oldest)
    assembler.feed(parse_line(_tagged(b"g:1-2-2", b"GPGGA,2")))

    assembler.feed(parse_line(_tagged(b"g:1-2-3", b"GPGGA,3")))

    record = assembler.take_discard()
    assert record is not None
    assert (record.cause, record.code, record.lines) == ("evicted", 1, (oldest,))
    assert assembler.open_groups == 2


def test_a_tick_past_the_age_limit_discards_the_open_group() -> None:
    first = parse_line(_tagged(b"g:1-2-7", b"GPGGA,1"))
    assembler = TagBlockGroupAssembler(timeout_ms=1_000)
    assembler.tick(10_000)
    assembler.feed(first)

    assembler.tick(11_000)
    assert assembler.take_discard() is None
    assembler.tick(11_001)

    record = assembler.take_discard()
    assert record is not None
    assert (record.cause, record.lines) == ("timed_out", (first,))


def _assembler_that_replaced_a_group() -> TagBlockGroupAssembler:
    assembler = TagBlockGroupAssembler()
    assembler.feed(parse_line(_tagged(b"g:1-3-7", b"GPGGA,1")))
    assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,2")))
    return assembler


def _assembler_that_timed_out_a_group() -> TagBlockGroupAssembler:
    assembler = TagBlockGroupAssembler(timeout_ms=1_000)
    assembler.tick(10_000)
    assembler.feed(parse_line(_tagged(b"g:1-3-7", b"GPGGA,1")))
    assembler.tick(15_000)
    return assembler


def _assembler_that_evicted_a_group() -> TagBlockGroupAssembler:
    assembler = TagBlockGroupAssembler(max_open_groups=1)
    assembler.feed(parse_line(_tagged(b"g:1-3-7", b"GPGGA,1")))
    assembler.feed(parse_line(_tagged(b"g:1-3-8", b"GPGGA,2")))
    return assembler


def _assembler_that_fed_a_group_a_line_out_of_order() -> TagBlockGroupAssembler:
    assembler = TagBlockGroupAssembler()
    assembler.feed(parse_line(_tagged(b"g:1-3-7", b"GPGGA,1")))
    with pytest.raises(EnvelopeGroupError) as raised:
        assembler.feed(parse_line(_tagged(b"g:3-3-7", b"GPGGA,3")))
    assert raised.value.variant == "line_out_of_order"
    return assembler


ASSEMBLER_WITH_A_DISCARD: dict[DiscardCause, Callable[[], TagBlockGroupAssembler]] = {
    "replaced": _assembler_that_replaced_a_group,
    "timed_out": _assembler_that_timed_out_a_group,
    "evicted": _assembler_that_evicted_a_group,
    "out_of_order": _assembler_that_fed_a_group_a_line_out_of_order,
}


@pytest.mark.parametrize("cause", get_args(DiscardCause))
def test_an_open_group_is_discarded_for_each_discard_cause(cause: DiscardCause) -> None:
    """`DiscardCause` is a copy of the strings the bindings return; this
    holds each member to a discarded group. A string the bindings gain
    is not caught: they export no list of what they return."""
    record = ASSEMBLER_WITH_A_DISCARD[cause]().take_discard()
    assert record is not None
    # The annotation is checked too: mypy and pyright fail this line when
    # the stub types `cause` as anything wider than the alias.
    read_back: DiscardCause = record.cause
    assert read_back == cause


def test_the_limits_and_the_age_limit_read_back() -> None:
    default = TagBlockGroupAssembler()
    chosen = TagBlockGroupAssembler(max_open_groups=4, max_lines=8, timeout_ms=500)
    floored = TagBlockGroupAssembler(max_open_groups=0, max_lines=0)

    assert (default.max_open_groups, default.max_lines, default.timeout_ms) == (16, 16, None)
    assert (chosen.max_open_groups, chosen.max_lines, chosen.timeout_ms) == (4, 8, 500)
    assert (floored.max_open_groups, floored.max_lines) == (1, 1)

    chosen.timeout_ms = None
    assert chosen.timeout_ms is None
    chosen.timeout_ms = 250
    assert chosen.timeout_ms == 250


def test_the_assembler_takes_its_limits_by_keyword_alone() -> None:
    with pytest.raises(TypeError, match="takes 0 positional arguments but 1 was given"):
        TagBlockGroupAssembler(4)  # type: ignore[call-arg]


def test_an_age_limit_assigned_later_applies_at_the_next_tick() -> None:
    assembler = TagBlockGroupAssembler()
    assembler.tick(0)
    assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,1")))
    assembler.tick(5_000)
    assert assembler.take_discard() is None

    assembler.timeout_ms = 1_000
    assembler.tick(5_000)

    record = assembler.take_discard()
    assert record is not None
    assert record.cause == "timed_out"


def test_a_group_opened_before_the_first_tick_does_not_time_out() -> None:
    assembler = TagBlockGroupAssembler(timeout_ms=1_000)
    assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,1")))

    assembler.tick(1_000_000)

    assert assembler.take_discard() is None
    assert assembler.open_groups == 1


@pytest.mark.parametrize(
    "limits",
    [
        {"max_open_groups": -1},
        {"max_lines": -1},
        {"max_lines": 2**32},
        {"timeout_ms": -1},
        {"timeout_ms": 2**64},
    ],
)
def test_a_limit_that_is_negative_or_too_large_raises_overflow_error(
    limits: dict[str, int],
) -> None:
    with pytest.raises(OverflowError):
        TagBlockGroupAssembler(**limits)


def test_records_and_groups_compare_by_what_they_hold() -> None:
    def discard_one() -> DiscardedGroup:
        assembler = TagBlockGroupAssembler()
        assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,1")))
        assembler.feed(parse_line(_tagged(b"g:1-2-7", b"GPGGA,2")))
        record = assembler.take_discard()
        assert record is not None
        return record

    def complete_one(body: bytes) -> TagBlockGroup:
        answer = TagBlockGroupAssembler().feed(parse_line(_tagged(b"g:1-1-7", body)))
        assert isinstance(answer, Grouped.Complete)
        return answer.group

    assert discard_one() == discard_one()
    assert hash(discard_one()) == hash(discard_one())
    assert complete_one(b"GPGGA,1") == complete_one(b"GPGGA,1")
    assert hash(complete_one(b"GPGGA,1")) == hash(complete_one(b"GPGGA,1"))
    assert complete_one(b"GPGGA,1") != complete_one(b"GPGGA,2")


def test_the_assembler_classes_have_no_dataclass_mirror() -> None:
    assembler = TagBlockGroupAssembler()
    first = parse(_tagged(b"g:1-2-7", b"GPGGA,1"))
    held = assembler.feed(first)
    assembler.feed(parse_line(_tagged(b"g:1-1-7", b"GPGGA,2")))
    record = assembler.take_discard()
    answer = assembler.feed(parse_line(_tagged(b"g:1-1-8", b"GPGGA,3")))
    assert isinstance(answer, Grouped.Complete)
    grouping = first.tag_blocks.grouping()

    for value in (held, answer, answer.group, record, grouping):
        with pytest.raises(TypeError, match="unrecognised marlin message type"):
            to_dataclass(value)

    # The lines of a group convert one by one, as any line does.
    assert isinstance(to_dataclass(answer.group.lines[0]), RawSentenceMirror)


# ---------------------------------------------------------------------
# The loop, through a parser
# ---------------------------------------------------------------------


def test_every_line_of_a_stream_is_accounted_for() -> None:
    stream = b"\r\n".join(
        [
            _tagged(b"g:1-2-1,s:r1", b"GPGGA,1"),
            _sentence(b"INHDT,99.0,T"),
            _tagged(b"g:2-2-1", b"GPGGA,2"),
            _tag_block(b"g:1-3-2"),
            _tagged(b"g:1-2-2", b"GPGGA,3"),
            _tagged(b"g:3-3-3", b"GPGGA,4"),
            _tagged(b"g:9", b"GPGGA,5"),
            b"",
        ]
    )
    parser = StreamingParser()
    parser.feed(stream)
    assembler = TagBlockGroupAssembler()
    fed = not_grouped = completed = errored = discarded = 0

    for line in parser.lines():
        fed += 1
        try:
            answer = assembler.feed(line)
        except EnvelopeGroupError:
            errored += 1
        else:
            if isinstance(answer, Grouped.NotGrouped):
                not_grouped += 1
            elif isinstance(answer, Grouped.Complete):
                completed += len(answer.group)
        while (record := assembler.take_discard()) is not None:
            discarded += len(record)

    assert fed == 7
    assert (not_grouped, completed, errored, discarded) == (1, 2, 2, 1)
    assert assembler.held_lines == 1
    assert fed == not_grouped + completed + errored + discarded + assembler.held_lines
