import pytest
from marlin.envelope import (
    OneShotParser, StreamingParser, RawSentence, EnvelopeError, parse,
)


GGA = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n"
GGA_NO_CRLF = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47"
PSXN = b"$PSXN,20,1,1,1,1*3B\r\n"   # proprietary — talker is None


def _xor(b: bytes) -> int:
    acc = 0
    for x in b:
        acc ^= x
    return acc


def _tag_block(tag: bytes) -> bytes:
    # A TAG block with a valid checksum and no sentence after it.
    return b"\\" + tag + b"*%02X\\" % _xor(tag)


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


def test_tag_block_preserved():
    # A TAG block `\...*hh\` is stripped from `raw` but its
    # content surfaces on the `tag_block` getter.
    bytes_in = _tag_sentence(b"c:1577836800", b"GPGGA,1,2,3")
    s = parse(bytes_in)
    assert s.tag_block == b"c:1577836800"
    assert s.sentence_type == "GGA"
    assert s.raw.startswith(b"$GPGGA")
    assert s.checksum_ok


def test_tag_block_checksum_status_is_reported():
    good = parse(_tag_sentence(b"c:1577836800", b"GPGGA,1,2,3"))
    assert good.tag_block_checksum_ok is True

    tag = b"c:1577836800"
    bad_bytes = (
        b"\\" + tag + b"*%02X\\" % (_xor(tag) ^ 0xFF)
        + b"$GPGGA,1,2,3*%02X" % _xor(b"GPGGA,1,2,3")
    )
    bad = parse(bad_bytes)
    assert bad.tag_block == tag
    assert bad.tag_block_checksum_ok is False

    assert parse(GGA).tag_block_checksum_ok is None
    assert good.as_dict()["tag_block_checksum_ok"] is True


def test_tag_block_source_and_unix_time():
    s = parse(_tag_sentence(b"s:r003669959,c:1577836800", b"GPGGA,1,2,3"))
    assert s.tag_block_source == b"r003669959"
    assert s.tag_block_unix_time == 1577836800

    unreadable = parse(_tag_sentence(b"c:12a4", b"GPGGA,1,2,3"))
    assert unreadable.tag_block_source is None
    assert unreadable.tag_block_unix_time is None

    # `s:` and `c:` given twice read as the last one.
    repeated = parse(_tag_sentence(b"s:first,c:1,s:second,c:2", b"GPGGA,1,2,3"))
    assert repeated.tag_block_source == b"second"
    assert repeated.tag_block_unix_time == 2

    untagged = parse(GGA)
    assert untagged.tag_block_source is None
    assert untagged.tag_block_unix_time is None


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
        assert s.tag_block is None


def test_several_tag_blocks_before_a_sentence_yield_it_with_the_last() -> None:
    frame = _tag_block(b"c:1577836800") + _tag_sentence(b"s:relay", b"GPGGA,1,2,3")

    parsed = parse(frame)
    assert parsed.sentence_type == "GGA"
    assert parsed.tag_block == b"s:relay"

    p = OneShotParser()
    p.feed(frame)
    pulled = p.next_sentence()
    assert pulled is not None and pulled.tag_block == b"s:relay"


def test_sentences_that_differ_in_an_earlier_tag_block_are_not_equal() -> None:
    relayed = _tag_sentence(b"s:relay", b"GPGGA,1,2,3")
    first = parse(_tag_block(b"c:1") + relayed)
    again = parse(_tag_block(b"c:1") + relayed)
    other = parse(_tag_block(b"c:2") + relayed)

    assert first.tag_block == other.tag_block == b"s:relay"
    assert first != other
    assert first == again
    assert hash(first) == hash(again)


def test_one_shot_iteration_over_a_truncated_frame() -> None:
    p = OneShotParser()
    p.feed(b"$GPGGA,1,2")
    with pytest.raises(EnvelopeError, match=r"missing the '\*' checksum delimiter"):
        list(p.iter(strict=True))

    p.feed(b"$GPGGA,1,2")
    assert list(p) == []  # lenient iteration skips the frame

    p.feed(GGA)
    assert [s.sentence_type for s in p] == ["GGA"]


def test_buffer_overflow_surfaces_variant():
    # Streaming buffer cap at 64 bytes; a 200-byte flood with no sentence
    # terminator forces the internal buffer to overflow, which the parser
    # reports on the next next_sentence() as BufferOverflow.
    p = StreamingParser(max_size=64)
    p.feed(b"$" + b"?" * 200)
    with pytest.raises(EnvelopeError) as ei:
        next(iter(p.iter(strict=True)))
    assert ei.value.variant == "buffer_overflow"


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
        # TAG-block-looking prefix with no closing `\`.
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
