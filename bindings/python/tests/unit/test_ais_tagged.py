"""Unit tests for the tagged pull of `AisParser`: a message with its TAG
blocks, and the TAG block groups a feed links with `g:`."""

from __future__ import annotations

from unittest.mock import patch

import pytest

from marlin import MarlinError
from marlin.ais import (
    AisError,
    AisMessage,
    AisParser,
    DiscardedPartial,
    GroupDiscardedError,
    PartialDiscardedError,
    PositionReportA,
    ReassemblyError,
    StaticAndVoyageA,
    TaggedAisMessage,
)
from marlin.dataclasses import AisMessage as AisMessageMirror
from marlin.dataclasses import to_dataclass
from marlin.envelope import DiscardedGroup, EnvelopeGroupError, RawSentence, TagBlocks

from .ais_vectors import AIVDM_TYPE1, AIVDM_TYPE5_FRAG1, AIVDM_TYPE5_FRAG2, aivdm
from .ais_vectors import tag_block as _tag_block


def _status_sentence() -> bytes:
    # A sentence that is not AIS, with a valid checksum and its line end.
    body = b"SAVSI,r1,3"
    checksum = 0
    for byte in body:
        checksum ^= byte
    return b"$" + body + b"*%02X\r\n" % checksum


def _lone_run(content: bytes) -> bytes:
    # A lone TAG block run with its line end.
    return _tag_block(content) + b"\r\n"


def _parser(
    source_mode: str,
    *,
    max_open_groups: int = 16,
    max_group_lines: int = 16,
    group_timeout_ms: int | None = None,
) -> AisParser:
    # A parser of either source mode, built with the same group arguments.
    constructor = AisParser.one_shot if source_mode == "one_shot" else AisParser.streaming
    return constructor(
        max_open_groups=max_open_groups,
        max_group_lines=max_group_lines,
        group_timeout_ms=group_timeout_ms,
    )


def _contents(tagged: TaggedAisMessage) -> list[bytes]:
    return [tag_block.content for tag_block in tagged.tag_blocks]


def test_a_tagged_message_has_the_message_and_the_run_of_its_sentence() -> None:
    plain = AisParser.streaming()
    plain.feed(AIVDM_TYPE1)
    message = plain.next_message()
    assert message is not None
    assert isinstance(message.body, PositionReportA)

    p = AisParser.streaming()
    p.feed(_tag_block(b"s:r1,c:1577836800") + AIVDM_TYPE1)
    tagged = p.next_tagged_message()

    assert isinstance(tagged, TaggedAisMessage)
    assert isinstance(tagged.message, AisMessage)
    assert isinstance(tagged.message.body, PositionReportA)
    assert tagged.message.body.mmsi == message.body.mmsi
    assert isinstance(tagged.tag_blocks, TagBlocks)
    assert tagged.tag_blocks.source == b"r1"
    assert tagged.tag_blocks.unix_time == 1_577_836_800
    assert p.next_tagged_message() is None


def test_an_untagged_message_has_an_empty_run() -> None:
    p = AisParser.one_shot()
    p.feed(AIVDM_TYPE1)
    tagged = p.next_tagged_message()

    assert tagged is not None
    assert len(tagged.tag_blocks) == 0
    assert tagged.tag_blocks.source is None


def test_a_message_of_two_fragments_has_the_tag_blocks_of_both() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"c:100") + AIVDM_TYPE5_FRAG1)
    assert p.next_tagged_message() is None
    p.feed(_tag_block(b"c:200") + AIVDM_TYPE5_FRAG2)
    tagged = p.next_tagged_message()

    assert tagged is not None
    assert isinstance(tagged.message.body, StaticAndVoyageA)
    assert _contents(tagged) == [b"c:100", b"c:200"]
    assert tagged.tag_blocks.unix_time == 200


def test_a_grouped_message_has_the_tag_blocks_of_its_whole_group() -> None:
    # `s:` and `c:` on the first line of the group alone, and a status
    # sentence as its last line.
    p = AisParser.streaming()
    p.feed(_tag_block(b"g:1-3-7,s:r1,c:100") + AIVDM_TYPE5_FRAG1)
    p.feed(_tag_block(b"g:2-3-7") + AIVDM_TYPE5_FRAG2)
    assert p.next_tagged_message() is None
    p.feed(_tag_block(b"g:3-3-7,n:5") + _status_sentence())

    tagged = p.next_tagged_message()
    assert tagged is not None
    assert isinstance(tagged.message.body, StaticAndVoyageA)
    assert tagged.tag_blocks.source == b"r1"
    assert tagged.tag_blocks.unix_time == 100
    assert _contents(tagged) == [b"g:1-3-7,s:r1,c:100", b"g:2-3-7", b"g:3-3-7,n:5"]
    # The status sentence is no AIS sentence, as for `next_message`.
    with pytest.raises(AisError, match="not an AIS"):
        p.next_tagged_message()
    assert p.next_tagged_message() is None


def test_next_message_ignores_g_and_yields_no_tag_block() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"g:1-2-7,s:r1") + AIVDM_TYPE1)

    message = p.next_message()

    assert isinstance(message, AisMessage)
    assert not hasattr(message, "tag_blocks")


def test_a_discarded_group_raises_with_the_record_and_decodes_none_of_its_lines() -> None:
    # A group of one line on the group code of an open group replaces it.
    p = AisParser.streaming()
    p.feed(_tag_block(b"g:1-2-7,s:old") + AIVDM_TYPE1)
    p.feed(_tag_block(b"g:1-1-7,s:new") + AIVDM_TYPE1)

    tagged = p.next_tagged_message()
    assert tagged is not None
    assert tagged.tag_blocks.source == b"new"
    with pytest.raises(GroupDiscardedError, match=r"group 7 discarded \(replaced\)") as raised:
        p.next_tagged_message()
    record = raised.value.group
    assert isinstance(record, DiscardedGroup)
    assert record.cause == "replaced"
    assert record.code == 7
    assert len(record) == 1
    (line,) = record.lines
    assert isinstance(line, RawSentence)
    assert line.tag_blocks.source == b"old"
    assert p.next_tagged_message() is None


def test_the_error_of_a_discarded_group_is_an_ais_error_and_no_reassembly_error() -> None:
    assert issubclass(GroupDiscardedError, AisError)
    assert issubclass(GroupDiscardedError, MarlinError)
    assert not issubclass(GroupDiscardedError, ReassemblyError)


@pytest.mark.parametrize(
    ("content", "variant"),
    [
        (b"g:x", "invalid_grouping"),
        (b"g:2-2-7", "line_out_of_order"),
        (b"g:1-17-7", "too_many_lines"),
    ],
)
def test_a_line_whose_g_cannot_be_used_raises_and_is_not_decoded(
    content: bytes, variant: str
) -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(content) + AIVDM_TYPE1)

    with pytest.raises(EnvelopeGroupError) as raised:
        p.next_tagged_message()
    assert raised.value.variant == variant
    assert p.next_tagged_message() is None


@pytest.mark.parametrize("source_mode", ["one_shot", "streaming"])
def test_max_group_lines_is_the_limit_a_total_is_held_to(source_mode: str) -> None:
    p = _parser(source_mode, max_group_lines=2)
    p.feed(_tag_block(b"g:1-3-7") + AIVDM_TYPE1)

    with pytest.raises(EnvelopeGroupError) as raised:
        p.next_tagged_message()
    assert raised.value.variant == "too_many_lines"
    assert raised.value.total == 3
    assert raised.value.max_lines == 2


@pytest.mark.parametrize("source_mode", ["one_shot", "streaming"])
def test_max_open_groups_evicts_the_oldest_open_group(source_mode: str) -> None:
    p = _parser(source_mode, max_open_groups=1)
    p.feed(_tag_block(b"g:1-2-7,s:old") + AIVDM_TYPE1)
    assert p.next_tagged_message() is None
    p.feed(_tag_block(b"g:1-2-8,s:new") + AIVDM_TYPE1)

    with pytest.raises(GroupDiscardedError, match=r"group 7 discarded \(evicted\)") as raised:
        p.next_tagged_message()
    assert raised.value.group.cause == "evicted"
    assert raised.value.group.code == 7


@pytest.mark.parametrize("source_mode", ["one_shot", "streaming"])
def test_group_timeout_ms_is_the_age_limit_of_an_open_group(source_mode: str) -> None:
    p = _parser(source_mode, group_timeout_ms=1_000)
    readings = iter([0, 5_000_000_000])
    with patch("time.monotonic_ns", side_effect=lambda: next(readings)):
        p.feed(_tag_block(b"g:1-2-7,s:r1") + AIVDM_TYPE1)
        assert p.next_tagged_message() is None
        with pytest.raises(GroupDiscardedError, match=r"discarded \(timed out\)"):
            p.next_tagged_message()


@pytest.mark.parametrize("source_mode", ["one_shot", "streaming"])
def test_the_group_arguments_are_keyword_only(source_mode: str) -> None:
    constructor = getattr(AisParser, source_mode)
    # One more positional argument than the constructor takes.
    arguments = (None, None, 1)

    with pytest.raises(TypeError, match="positional argument"):
        constructor(*arguments)


def test_a_line_out_of_order_raises_for_itself_then_for_its_group() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"g:1-3-7,s:r1") + AIVDM_TYPE1)
    p.feed(_tag_block(b"g:3-3-7") + AIVDM_TYPE1)

    with pytest.raises(EnvelopeGroupError) as line_error:
        p.next_tagged_message()
    assert line_error.value.variant == "line_out_of_order"
    with pytest.raises(GroupDiscardedError, match=r"discarded \(out of order\)") as raised:
        p.next_tagged_message()
    assert raised.value.group.cause == "out_of_order"
    assert len(raised.value.group) == 1
    assert p.next_tagged_message() is None


def test_manual_tick_times_out_an_open_group() -> None:
    p = AisParser.streaming(group_timeout_ms=1_000, clock="manual")
    p.tick(now_ms=0)
    p.feed(_tag_block(b"g:1-2-7,s:r1") + AIVDM_TYPE1)
    assert p.next_tagged_message() is None

    p.tick(now_ms=5_000)

    with pytest.raises(GroupDiscardedError, match=r"discarded \(timed out\)") as raised:
        p.next_tagged_message()
    assert raised.value.group.cause == "timed_out"
    assert p.next_tagged_message() is None


def test_the_manual_clock_of_the_groups_starts_at_zero() -> None:
    # A line fed before the first tick() is stamped 0, as a fragment is.
    p = AisParser.streaming(group_timeout_ms=1_000, clock="manual")
    p.feed(_tag_block(b"g:1-2-7,s:r1") + AIVDM_TYPE1)
    assert p.next_tagged_message() is None

    p.tick(now_ms=5_000)

    with pytest.raises(GroupDiscardedError, match=r"discarded \(timed out\)"):
        p.next_tagged_message()


def test_one_manual_tick_times_out_a_partial_and_an_open_group_alike() -> None:
    p = AisParser.streaming(timeout_ms=1_000, group_timeout_ms=1_000, clock="manual")
    p.tick(now_ms=0)
    p.feed(aivdm(2, 1, 1, "B", b"XXXXXXX", 0))
    p.feed(_tag_block(b"g:1-2-7") + AIVDM_TYPE1)
    assert p.next_tagged_message() is None

    p.tick(now_ms=5_000)

    with pytest.raises(PartialDiscardedError, match=r"timed out, fragments held: 1") as raised:
        p.next_tagged_message()
    record = raised.value.partial
    assert isinstance(record, DiscardedPartial)
    assert record.cause == "timed_out"
    assert record.fragments == 1
    assert record.channel == b"B"
    assert record.sequential_id == 1
    with pytest.raises(GroupDiscardedError, match=r"discarded \(timed out\)"):
        p.next_tagged_message()
    assert p.next_tagged_message() is None


def test_one_auto_clock_reading_times_out_a_partial_and_an_open_group_alike() -> None:
    readings = iter([0, 5_000_000_000])
    with patch("time.monotonic_ns", side_effect=lambda: next(readings)):
        p = AisParser.streaming(timeout_ms=1_000, group_timeout_ms=1_000)
        p.feed(aivdm(2, 1, 1, "B", b"XXXXXXX", 0))
        p.feed(_tag_block(b"g:1-2-7") + AIVDM_TYPE1)
        assert p.next_tagged_message() is None
        with pytest.raises(ReassemblyError, match=r"timed out, fragments held: 1"):
            p.next_tagged_message()
    # The second reading was the last: the record of the group was
    # queued by it.
    with patch("time.monotonic_ns", return_value=5_000_000_000):
        with pytest.raises(GroupDiscardedError, match=r"discarded \(timed out\)"):
            p.next_tagged_message()


def test_tick_on_an_auto_clock_with_an_age_limit_on_the_groups_raises() -> None:
    p = AisParser.streaming(group_timeout_ms=1_000)

    with pytest.raises(ValueError, match='only valid when clock="manual"'):
        p.tick(now_ms=1_000)


def test_the_tagged_pull_reads_no_clock_when_no_age_limit_is_set() -> None:
    with patch("time.monotonic_ns", side_effect=RuntimeError("clock read")):
        p = AisParser.streaming()
        p.feed(_tag_block(b"s:r1") + AIVDM_TYPE1)

        assert p.next_tagged_message() is not None


def test_next_message_reads_no_clock_for_the_age_limit_of_the_groups() -> None:
    # `next_message()` assembles no group, so that limit is nothing to it.
    with patch("time.monotonic_ns", side_effect=RuntimeError("clock read")):
        p = AisParser.streaming(group_timeout_ms=1_000)
        p.feed(AIVDM_TYPE1)

        assert p.next_message() is not None
        with pytest.raises(RuntimeError, match="clock read"):
            p.next_tagged_message()


def test_tagged_iterates_the_messages_and_skips_a_marlin_error_when_lenient() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"s:first") + AIVDM_TYPE1)
    p.feed(_tag_block(b"g:x") + AIVDM_TYPE1)
    p.feed(_tag_block(b"g:1-2-7,s:old") + AIVDM_TYPE1)
    p.feed(_tag_block(b"g:1-1-7,s:new") + AIVDM_TYPE1)
    p.feed(_lone_run(b"c:5"))
    p.feed(_tag_block(b"s:last") + AIVDM_TYPE1)

    sources = [tagged.tag_blocks.source for tagged in p.tagged()]

    # The unreadable `g:` and the record of the replaced group are
    # skipped; the lone run yields nothing.
    assert sources == [b"first", b"new", b"last"]


def test_tagged_raises_the_marlin_error_when_strict() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"s:first") + AIVDM_TYPE1)
    p.feed(_tag_block(b"g:x") + AIVDM_TYPE1)
    p.feed(_tag_block(b"s:last") + AIVDM_TYPE1)

    it = p.tagged(strict=True)

    assert next(it).tag_blocks.source == b"first"
    with pytest.raises(EnvelopeGroupError) as raised:
        next(it)
    assert raised.value.variant == "invalid_grouping"
    assert next(it).tag_blocks.source == b"last"
    with pytest.raises(StopIteration):
        next(it)


def test_a_for_loop_over_the_parser_still_yields_messages_with_no_tag_block() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"s:r1") + AIVDM_TYPE1)

    messages = list(p)

    assert len(messages) == 1
    assert isinstance(messages[0], AisMessage)


def test_a_tagged_message_shows_its_message_and_its_run() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"s:r1") + AIVDM_TYPE1)
    tagged = p.next_tagged_message()

    assert tagged is not None
    assert repr(tagged).startswith("TaggedAisMessage(message=AisMessage(")
    assert "tag_blocks=TagBlocks(" in repr(tagged)


def test_lenient_tagged_raises_an_exception_that_is_no_marlin_error() -> None:
    with patch("time.monotonic_ns", side_effect=RuntimeError("clock read")):
        p = AisParser.streaming(group_timeout_ms=1_000)
        p.feed(_tag_block(b"s:r1") + AIVDM_TYPE1)

        with pytest.raises(RuntimeError, match="clock read"):
            list(p.tagged())


def test_a_tagged_message_has_no_dataclass_mirror_and_its_parts_convert() -> None:
    p = AisParser.streaming()
    p.feed(_tag_block(b"s:r1") + AIVDM_TYPE1)
    tagged = p.next_tagged_message()
    assert tagged is not None

    with pytest.raises(TypeError, match="unrecognised marlin message type"):
        to_dataclass(tagged)
    assert isinstance(to_dataclass(tagged.message), AisMessageMirror)
