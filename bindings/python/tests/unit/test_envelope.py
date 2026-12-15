import pytest
from marlin.envelope import (
    OneShotParser, StreamingParser, RawSentence, EnvelopeError, TagBlock, TagBlocks,
    parse, parse_line,
)


GGA = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n"
GGA_NO_CRLF = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47"
PSXN = b"$PSXN,20,1,1,1,1*3B\r\n"   # proprietary — talker is None


def _xor(b: bytes) -> int:
    acc = 0
    for x in b:
        acc ^= x
    return acc


def _sentence_of(length: int) -> bytes:
    # A sentence of exactly `length` bytes, with no line end after it.
    body = b"GPGGA," + b"1" * (length - 10)
    return b"$" + body + b"*%02X" % _xor(body)


def _tag_block(tag: bytes) -> bytes:
    # A TAG block with a valid checksum and no sentence after it.
    return b"\\" + tag + b"*%02X\\" % _xor(tag)


def _tag_block_with_bad_checksum(tag: bytes) -> bytes:
    # Well-formed, with a checksum that does not match its content.
    return b"\\" + tag + b"*%02X\\" % (_xor(tag) ^ 0xFF)


def _tag_sentence(tag: bytes, body: bytes, terminator: bytes = b"\r\n") -> bytes:
    # Mirrors marlin-nmea-envelope's testing::build_with_tag.
    return (
        b"\\" + tag + b"*%02X\\" % _xor(tag)
        + b"$" + body + b"*%02X" % _xor(body)
        + terminator
    )


def test_oneshot_single_sentence():
    p = OneShotParser()
    p.feed(GGA)
    s = p.next_sentence()
    assert isinstance(s, RawSentence)
    assert s.talker == b"GP"
    assert s.sentence_type == "GGA"
    assert s.checksum_ok
    assert len(s.fields) == 14


def test_oneshot_no_terminator():
    p = OneShotParser()
    p.feed(GGA_NO_CRLF)
    s = p.next_sentence()
    assert s is not None
    assert s.sentence_type == "GGA"


def test_streaming_two_sentences_one_feed():
    p = StreamingParser()
    p.feed(GGA + GGA)
    sentences = list(p)
    assert len(sentences) == 2
    assert all(s.sentence_type == "GGA" for s in sentences)


def test_streaming_split_sentence():
    p = StreamingParser()
    p.feed(GGA[:20])
    assert p.next_sentence() is None
    p.feed(GGA[20:])
    s = p.next_sentence()
    assert s is not None
    assert s.sentence_type == "GGA"


def test_proprietary_talker_none():
    p = OneShotParser()
    p.feed(PSXN)
    s = p.next_sentence()
    assert s is not None
    assert s.talker is None
    assert s.sentence_type == "PSXN"


def test_rawsentence_frozen():
    p = OneShotParser()
    p.feed(GGA)
    s = p.next_sentence()
    assert s is not None
    with pytest.raises(
        AttributeError,
        match="attribute 'sentence_type' of 'marlin.envelope.RawSentence' objects is not writable",
    ):
        # Intentionally assign to a read-only property to prove immutability;
        # pyright correctly flags the assignment, which is the point of the test.
        s.sentence_type = "FAKE"  # pyright: ignore[reportAttributeAccessIssue]


def test_strict_iteration_raises():
    # A sentence-shaped payload with a bad checksum reaches the parser
    # (garbage before a `$` is silently discarded in streaming mode, but
    # framing errors on a complete sentence surface as an error).
    p = StreamingParser()
    p.feed(b"$GPGGA,nothing*FF\r\n")
    with pytest.raises(EnvelopeError) as ei:
        list(p.iter(strict=True))
    assert ei.value.variant == "checksum_mismatch"


def test_lenient_iteration_skips_garbage():
    p = StreamingParser()
    p.feed(b"garbage " + GGA)
    sentences = list(p)
    assert len(sentences) == 1
    assert sentences[0].sentence_type == "GGA"


def test_lenient_iteration_skips_a_checksum_mismatch() -> None:
    # The streaming parser reports the bad checksum as an `EnvelopeError`;
    # lenient iteration skips it and yields the sentence after it.
    p = StreamingParser()
    p.feed(b"$GPGGA,nothing*FF\r\n" + GGA)
    assert [s.sentence_type for s in p] == ["GGA"]


def test_next_sentence_raises_on_error():
    # Force a checksum error on a complete-looking sentence.
    bad = b"$GPGGA,nothing*FF\r\n"
    p = OneShotParser()
    p.feed(bad)
    with pytest.raises(EnvelopeError) as ei:
        p.next_sentence()
    assert hasattr(ei.value, "variant")
    assert ei.value.variant == "checksum_mismatch"


def test_parse_convenience():
    s = parse(GGA_NO_CRLF)
    assert s.sentence_type == "GGA"
    assert s.talker == b"GP"


def test_parse_raises_on_bad_input():
    with pytest.raises(EnvelopeError) as ei:
        parse(b"not a sentence")
    assert ei.value.variant == "missing_start_delimiter"


def test_raw_sentence_repr_prints_python_values_and_counts_its_fields() -> None:
    one_field = b"GPHDT,12.5"

    assert repr(parse(GGA)) == (
        "RawSentence(talker=b'GP', sentence_type='GGA', 14 fields, checksum_ok=True)"
    )
    # A proprietary sentence has no talker.
    assert repr(parse(PSXN)) == (
        "RawSentence(talker=None, sentence_type='PSXN', 5 fields, checksum_ok=True)"
    )
    assert repr(parse(b"$" + one_field + b"*%02X" % _xor(one_field))) == (
        "RawSentence(talker=b'GP', sentence_type='HDT', 1 field, checksum_ok=True)"
    )


def test_tag_block_repr_prints_its_content_as_python_prints_bytes() -> None:
    run = parse(_tag_block(b"c:1") + GGA).tag_blocks

    assert repr(run[0]) == "TagBlock(content=b'c:1', checksum_ok=True)"
    assert repr(run) == f"TagBlocks(1 TAG block, {run.bytes!r})"


def test_tag_blocks_holds_the_tag_block_before_the_sentence() -> None:
    # A TAG block `\\...*hh\\` is stripped from `raw` and is the one TAG
    # block of the sentence's run.
    s = parse(_tag_sentence(b"c:1577836800", b"GPGGA,1,2,3"))

    assert isinstance(s.tag_blocks, TagBlocks)
    assert len(s.tag_blocks) == 1
    tag_block = s.tag_blocks[0]
    assert isinstance(tag_block, TagBlock)
    assert tag_block.content == b"c:1577836800"
    assert tag_block.checksum_ok is True
    assert s.sentence_type == "GGA"
    assert s.raw.startswith(b"$GPGGA")
    assert s.checksum_ok


def test_tag_blocks_is_empty_for_a_sentence_without_a_tag_block() -> None:
    run = parse(GGA).tag_blocks

    assert isinstance(run, TagBlocks)
    assert len(run) == 0
    assert not run
    assert list(run) == []
    assert run.bytes == b""
    assert run.source is None
    assert run.unix_time is None
    assert run.fields == ()
    assert run.checksums_ok is True


def test_tag_blocks_holds_every_tag_block_in_the_order_sent() -> None:
    run_bytes = (
        _tag_block(b"g:1-1-7") + _tag_block(b"c:1577836800") + _tag_block(b"s:relay")
    )
    frame = run_bytes + b"$GPGGA,1,2,3*%02X\r\n" % _xor(b"GPGGA,1,2,3")
    one_shot = OneShotParser()
    one_shot.feed(frame)
    streaming = StreamingParser()
    streaming.feed(frame)

    for s in (parse(frame), one_shot.next_sentence(), streaming.next_sentence()):
        assert s is not None
        run = s.tag_blocks
        assert [t.content for t in run] == [b"g:1-1-7", b"c:1577836800", b"s:relay"]
        assert len(run) == 3
        assert run[0].content == b"g:1-1-7"
        assert run[2].content == b"s:relay"
        assert run[-1].content == b"s:relay"
        assert run[-3].content == b"g:1-1-7"
        assert run.bytes == run_bytes
        for out_of_range in (3, -4, 2**70, -(2**70)):
            with pytest.raises(IndexError, match="TagBlocks index out of range"):
                run[out_of_range]


def test_tag_blocks_can_be_reversed_and_searched_and_takes_no_slice() -> None:
    frame = _tag_block(b"g:1-1-7") + _tag_sentence(b"s:relay", b"GPGGA,1,2,3")
    run = parse(frame).tag_blocks
    elsewhere = parse(_tag_sentence(b"c:5", b"GPGGA,1,2,3")).tag_blocks[0]

    assert [t.content for t in reversed(run)] == [b"s:relay", b"g:1-1-7"]
    assert run[1] in run
    assert elsewhere not in run
    assert [t.content for t in tuple(run)[0:1]] == [b"g:1-1-7"]
    with pytest.raises(TypeError, match="cannot be interpreted as an integer"):
        run[0:1]  # type: ignore[index]


def test_each_tag_block_of_a_run_reports_its_own_checksum_status() -> None:
    sentence = b"$GPGGA,1,2,3*%02X" % _xor(b"GPGGA,1,2,3")
    good = _tag_block(b"s:relay")
    bad = _tag_block_with_bad_checksum(b"c:1577836800")

    first_mismatches = parse(bad + good + sentence).tag_blocks
    assert [t.checksum_ok for t in first_mismatches] == [False, True]
    assert first_mismatches.checksums_ok is False

    all_match = parse(good + good + sentence).tag_blocks
    assert [t.checksum_ok for t in all_match] == [True, True]
    assert all_match.checksums_ok is True


def test_a_tag_block_reads_its_source_time_and_fields() -> None:
    tag_block = parse(
        _tag_sentence(b"s:r003669959,nocolon,c:1577836800", b"GPGGA,1,2,3")
    ).tag_blocks[0]
    assert tag_block.source == b"r003669959"
    assert tag_block.unix_time == 1577836800
    assert tag_block.fields == ((b"s", b"r003669959"), (b"c", b"1577836800"))

    unreadable = parse(_tag_sentence(b"c:12a4", b"GPGGA,1,2,3")).tag_blocks[0]
    assert unreadable.source is None
    assert unreadable.unix_time is None

    # `s:` and `c:` given twice read as the last one.
    repeated = parse(_tag_sentence(b"s:first,c:1,s:second,c:2", b"GPGGA,1,2,3")).tag_blocks[0]
    assert repeated.source == b"second"
    assert repeated.unix_time == 2


def test_a_run_reads_the_last_source_and_time_sent_in_it() -> None:
    # A relay that adds only its own source: the time is in the TAG block of
    # the receiver, which is the first.
    frame = _tag_block(b"c:100,s:r1") + _tag_sentence(b"s:relay", b"GPGGA,1,2,3")

    run = parse(frame).tag_blocks

    assert run.source == b"relay"
    assert run.unix_time == 100
    assert run.fields == ((b"c", b"100"), (b"s", b"r1"), (b"s", b"relay"))
    assert run[0].source == b"r1"
    assert run[-1].unix_time is None

    unreadable_last = parse(
        _tag_block(b"c:100") + _tag_sentence(b"c:later", b"GPGGA,1,2,3")
    ).tag_blocks
    assert unreadable_last.unix_time is None


def test_the_flattened_tag_block_properties_are_gone() -> None:
    s = parse(_tag_sentence(b"s:r1,c:1577836800", b"GPGGA,1,2,3"))

    for name in (
        "tag_block",
        "tag_block_checksum_ok",
        "tag_block_source",
        "tag_block_unix_time",
    ):
        assert not hasattr(s, name)
        assert name not in s.as_dict()


def test_as_dict_lists_one_dict_for_each_tag_block() -> None:
    frame = _tag_block_with_bad_checksum(b"c:100,s:r1") + _tag_sentence(
        b"s:relay", b"GPGGA,1,2,3"
    )

    assert parse(frame).as_dict()["tag_blocks"] == [
        {
            "content": b"c:100,s:r1",
            "checksum_ok": False,
            "source": b"r1",
            "unix_time": 100,
            "fields": ((b"c", b"100"), (b"s", b"r1")),
        },
        {
            "content": b"s:relay",
            "checksum_ok": True,
            "source": b"relay",
            "unix_time": None,
            "fields": ((b"s", b"relay"),),
        },
    ]
    assert parse(GGA).as_dict()["tag_blocks"] == []


def test_runs_compare_by_the_bytes_sent_and_tag_blocks_by_what_they_hold() -> None:
    sentence = b"$GPGGA,1,2,3*%02X" % _xor(b"GPGGA,1,2,3")
    run = parse(_tag_block(b"c:1") + _tag_block(b"s:relay") + sentence).tag_blocks
    same = parse(_tag_block(b"c:1") + _tag_block(b"s:relay") + sentence).tag_blocks
    other = parse(_tag_block(b"c:2") + _tag_block(b"s:relay") + sentence).tag_blocks

    assert run == same
    assert hash(run) == hash(same)
    assert run != other
    assert run[1] == other[1]
    assert hash(run[1]) == hash(other[1])
    assert run[0] != other[0]
    assert "c:1" in repr(run[0])
    assert "2 TAG blocks" in repr(run)

    # The same TAG block with its checksum in either case: the two hold
    # the same content and status, and were sent as different bytes.
    upper = parse(b"\\s:relay*2A\\" + sentence).tag_blocks
    lower = parse(b"\\s:relay*2a\\" + sentence).tag_blocks
    assert upper[0] == lower[0]
    assert hash(upper[0]) == hash(lower[0])
    assert upper != lower

    # Two mismatching checksums hold the same content and status; the
    # matching one (0x6C) holds another status.
    mismatching = parse(b"\\c:5*00\\" + sentence).tag_blocks
    also_mismatching = parse(b"\\c:5*01\\" + sentence).tag_blocks
    matching = parse(b"\\c:5*6C\\" + sentence).tag_blocks
    assert mismatching != also_mismatching
    assert mismatching[0] == also_mismatching[0]
    assert mismatching[0] != matching[0]


def test_streaming_clear_discards_buffered_bytes():
    p = StreamingParser()
    p.feed(b"$GPGGA,1,2")  # a truncated datagram
    assert p.next_sentence() is None

    assert p.clear() == len(b"$GPGGA,1,2")
    p.feed(GGA)

    s = p.next_sentence()
    assert s is not None and s.sentence_type == "GGA"
    assert p.next_sentence() is None
    assert p.clear() == 0


def test_one_shot_truncated_frame_raises_and_keeps_the_next_frame() -> None:
    p = OneShotParser()
    p.feed(b"$GPGGA,1,2")  # a frame that ends before the checksum
    with pytest.raises(EnvelopeError, match=r"missing the '\*' checksum delimiter") as ei:
        p.next_sentence()
    assert ei.value.variant == "missing_checksum_delimiter"
    assert p.next_sentence() is None

    p.feed(GGA)
    s = p.next_sentence()
    assert s is not None and s.sentence_type == "GGA"


def test_one_shot_frame_with_no_sentence_yields_none_and_keeps_the_next_frame() -> None:
    for frame in (b"\r\n", _tag_block(b"c:1577836800")):
        p = OneShotParser()
        p.feed(frame)
        assert p.next_sentence() is None

        p.feed(GGA)
        s = p.next_sentence()
        assert s is not None and s.sentence_type == "GGA"
        assert len(s.tag_blocks) == 0


def test_sentences_that_differ_in_an_earlier_tag_block_are_not_equal() -> None:
    relayed = _tag_sentence(b"s:relay", b"GPGGA,1,2,3")
    first = parse(_tag_block(b"c:1") + relayed)
    again = parse(_tag_block(b"c:1") + relayed)
    other = parse(_tag_block(b"c:2") + relayed)

    assert first.tag_blocks[-1] == other.tag_blocks[-1]
    assert first != other
    assert first == again
    assert hash(first) == hash(again)


# ---------- lines: a sentence, or a lone TAG block run ----------


def test_parse_line_returns_a_lone_tag_block_run() -> None:
    for frame in (
        _tag_block(b"g:1-2-7") + _tag_block(b"c:1577836800"),
        _tag_block(b"g:1-2-7") + _tag_block(b"c:1577836800") + b"\r\n",
    ):
        line = parse_line(frame)

        assert isinstance(line, TagBlocks)
        assert [t.content for t in line] == [b"g:1-2-7", b"c:1577836800"]
        assert line.unix_time == 1577836800


def test_parse_line_returns_a_sentence_as_parse_does() -> None:
    frame = _tag_block(b"c:1") + _tag_sentence(b"s:relay", b"GPGGA,1,2,3")

    line = parse_line(frame)

    assert isinstance(line, RawSentence)
    assert line == parse(frame)


@pytest.mark.parametrize(
    ("frame", "variant"),
    [
        (b"", "missing_start_delimiter"),
        (b"\r\n", "missing_start_delimiter"),
        (b"garbage", "missing_start_delimiter"),
        (b"$GPGGA,1,2", "missing_checksum_delimiter"),
        (b"\\no_close_backslash", "malformed_tag_block"),
        (_tag_block(b"c:1577836800") + b"junk", "malformed_tag_block"),
    ],
)
def test_parse_line_raises_for_a_fault(frame: bytes, variant: str) -> None:
    with pytest.raises(EnvelopeError) as ei:
        parse_line(frame)
    assert ei.value.variant == variant


def test_one_shot_next_line_yields_a_lone_run_where_next_sentence_yields_none() -> None:
    frame = _tag_block(b"g:1-2-7") + _tag_block(b"c:1577836800")

    by_line = OneShotParser()
    by_line.feed(frame)
    line = by_line.next_line()
    assert isinstance(line, TagBlocks)
    assert [t.content for t in line] == [b"g:1-2-7", b"c:1577836800"]
    assert by_line.next_line() is None

    # The lone run is not attached to the sentence of the next frame.
    by_line.feed(GGA)
    sentence = by_line.next_line()
    assert isinstance(sentence, RawSentence)
    assert len(sentence.tag_blocks) == 0

    by_sentence = OneShotParser()
    by_sentence.feed(frame)
    assert by_sentence.next_sentence() is None


def test_one_shot_next_line_yields_none_for_a_blank_frame() -> None:
    p = OneShotParser()
    p.feed(b"\r\n")
    assert p.next_line() is None


def test_one_shot_next_line_raises_for_a_faulty_frame() -> None:
    p = OneShotParser()
    p.feed(b"$GPGGA,1,2")
    with pytest.raises(EnvelopeError) as ei:
        p.next_line()
    assert ei.value.variant == "missing_checksum_delimiter"


_GROUP_STREAM = (
    _tag_block(b"g:1-2-7,s:r1,c:1577836800") + b"\r\n"
    + _tag_sentence(b"g:2-2-7", b"GPGGA,1,2,3")
    + b"$GPGGA,1,2\r\n"
    + GGA
)


def test_streaming_next_line_yields_lines_in_the_order_sent() -> None:
    p = StreamingParser()
    p.feed(_GROUP_STREAM)

    lone = p.next_line()
    assert isinstance(lone, TagBlocks)
    assert lone.source == b"r1"

    grouped = p.next_line()
    assert isinstance(grouped, RawSentence)
    assert [t.content for t in grouped.tag_blocks] == [b"g:2-2-7"]
    # The envelope links no lines: the source was sent on the lone run.
    assert grouped.tag_blocks.source is None

    with pytest.raises(EnvelopeError) as ei:
        p.next_line()
    assert ei.value.variant == "missing_checksum_delimiter"

    untagged = p.next_line()
    assert isinstance(untagged, RawSentence)
    assert len(untagged.tag_blocks) == 0
    assert p.next_line() is None


def test_streaming_run_waits_for_what_follows_it() -> None:
    p = StreamingParser()
    p.feed(_tag_block(b"c:1"))
    assert p.next_line() is None

    p.feed(b"\r\n")
    assert isinstance(p.next_line(), TagBlocks)


def test_lines_iterates_sentences_and_lone_runs_and_skips_a_fault() -> None:
    parser = StreamingParser()
    parser.feed(_GROUP_STREAM)

    kinds = [type(line).__name__ for line in parser.lines()]

    assert kinds == ["TagBlocks", "RawSentence", "RawSentence"]


def test_strict_lines_raises_at_a_fault_and_resumes_after_it() -> None:
    p = StreamingParser()
    p.feed(_GROUP_STREAM)
    lines = p.lines(strict=True)

    assert isinstance(next(lines), TagBlocks)
    assert isinstance(next(lines), RawSentence)
    with pytest.raises(EnvelopeError) as ei:
        next(lines)
    assert ei.value.variant == "missing_checksum_delimiter"
    assert isinstance(next(lines), RawSentence)
    with pytest.raises(StopIteration):
        next(lines)


def test_one_shot_lines_yields_the_lone_run_of_a_frame() -> None:
    p = OneShotParser()
    p.feed(_tag_block(b"c:1577836800"))

    lines = list(p.lines())

    assert len(lines) == 1
    assert isinstance(lines[0], TagBlocks)


def test_lines_and_sentence_iteration_on_one_parser_lose_and_repeat_nothing() -> None:
    p = StreamingParser()
    p.feed(GGA + _tag_block(b"c:1") + b"\r\n" + PSXN + _tag_block(b"c:2") + b"\r\n" + GGA)

    first = next(p.lines())
    second = next(iter(p))
    rest = list(p.lines())

    assert isinstance(first, RawSentence) and first.sentence_type == "GGA"
    # Sentence iteration steps past the lone run before the PSXN sentence.
    assert second.sentence_type == "PSXN"
    assert [type(line).__name__ for line in rest] == ["TagBlocks", "RawSentence"]


def test_iterating_a_parser_still_yields_sentences_only() -> None:
    for strict in (False, True):
        p = StreamingParser()
        p.feed(_tag_block(b"c:1") + b"\r\n" + GGA + _tag_block(b"c:2") + b"\r\n")
        assert [type(s) for s in p.iter(strict=strict)] == [RawSentence]

    p = StreamingParser()
    p.feed(_tag_block(b"c:1") + b"\r\n" + GGA)
    assert [type(s) for s in p] == [RawSentence]
    p.feed(_tag_block(b"c:1") + b"\r\n" + GGA)
    sentence = p.next_sentence()
    assert isinstance(sentence, RawSentence)
    assert p.next_sentence() is None


def test_one_shot_iteration_over_a_truncated_frame() -> None:
    p = OneShotParser()
    p.feed(b"$GPGGA,1,2")
    with pytest.raises(EnvelopeError, match=r"missing the '\*' checksum delimiter"):
        list(p.iter(strict=True))

    p.feed(b"$GPGGA,1,2")
    assert list(p) == []  # lenient iteration skips the frame

    p.feed(GGA)
    assert [s.sentence_type for s in p] == ["GGA"]


def test_a_line_past_the_maximum_line_length_surfaces_its_variant() -> None:
    # A `$` begins a sentence, and 400 bytes follow with nothing to end
    # it: the line cannot end within 128 bytes.
    p = StreamingParser(max_line_len=128)
    p.feed(b"$" + b"?" * 400)
    with pytest.raises(EnvelopeError, match="maximum line length of 128 bytes") as ei:
        next(iter(p.iter(strict=True)))
    assert ei.value.variant == "line_too_long"

    # The rest of the line is skipped, and the parser scans on.
    p.feed(GGA)
    assert [s.sentence_type for s in p.iter(strict=True)] == ["GGA"]


def test_the_default_maximum_line_length_is_4096_bytes() -> None:
    longest = _sentence_of(4096)
    p = StreamingParser()
    p.feed(longest)
    assert [s.raw for s in p.iter(strict=True)] == [longest]

    p = StreamingParser()
    p.feed(_sentence_of(4097))
    with pytest.raises(EnvelopeError, match="maximum line length of 4096 bytes") as ei:
        next(iter(p.iter(strict=True)))
    assert ei.value.variant == "line_too_long"


def test_a_feed_many_times_the_maximum_line_length_yields_every_sentence() -> None:
    # Lenient iteration, which would skip an error: none of the feed is
    # lost, whatever its size.
    stream = GGA * 2000
    assert len(stream) > 1000 * 128
    p = StreamingParser(max_line_len=128)
    p.feed(stream)
    assert sum(1 for _ in p) == 2000


def test_streaming_parser_takes_the_maximum_line_length_by_keyword_alone() -> None:
    with pytest.raises(TypeError, match="takes 0 positional arguments but 1 was given"):
        StreamingParser(4096)  # type: ignore[call-arg]


@pytest.mark.parametrize(
    "bytes_in,expected_variant",
    [
        # No `$`/`!` prefix: parse_sentence bails at start_delim.
        (b"garbage", "missing_start_delimiter"),
        # Body has no `*` to introduce the checksum.
        (b"$GPGGA,foo", "missing_checksum_delimiter"),
        # `*` is present but the two hex digits are non-hex.
        (b"$GPGGA,foo*ZZ", "invalid_checksum_digits"),
        # Structurally valid sentence with a deliberately-wrong checksum.
        (b"$GPGGA,nothing*FF", "checksum_mismatch"),
        # The three bytes of the sentence type are not UTF-8.
        (b"$GP\xff\xff\xff,1*%02X" % _xor(b"GP\xff\xff\xff,1"), "invalid_utf8_in_sentence_type"),
        # Non-proprietary address is only 1 byte long before the first comma.
        (b"$X,f*12", "talker_too_short"),
        # An unclosed TAG block.
        (b"\\no_close_backslash", "malformed_tag_block"),
        # A well-formed TAG block with something other than a sentence
        # after it.
        (_tag_block(b"c:1577836800") + b"junk", "malformed_tag_block"),
        # A TAG block alone is valid, and holds no sentence to return.
        (_tag_block(b"c:1577836800"), "missing_start_delimiter"),
    ],
)
def test_envelope_error_variant(bytes_in: bytes, expected_variant: str):
    with pytest.raises(EnvelopeError) as ei:
        parse(bytes_in)
    assert ei.value.variant == expected_variant
