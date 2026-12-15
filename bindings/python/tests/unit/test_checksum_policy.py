"""Unit tests for the checksum policy of a parser: what the parser demands
of a sentence's checksum before it yields the sentence."""

from __future__ import annotations

import pytest

from marlin.ais import AisError, AisParser, PositionReportA
from marlin.dataclasses import RawSentence as RawSentenceMirror
from marlin.dataclasses import to_dataclass
from marlin.envelope import (
    ChecksumPolicy,
    EnvelopeError,
    Grouped,
    OneShotParser,
    RawSentence,
    StreamingParser,
    TagBlockGroupAssembler,
    parse,
    parse_line,
)
from marlin.nmea import Gga, Nmea0183Parser

from .ais_vectors import AIVDM_TYPE1
from .ais_vectors import tag_block as _tag_block

GGA = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n"
# The same sentence as a device that sends no checksum writes it, and with
# a checksum that does not match.
GGA_NO_CHECKSUM = GGA.replace(b"*47", b"")
GGA_WRONG_CHECKSUM = GGA.replace(b"*47", b"*48")
AIVDM_NO_CHECKSUM = AIVDM_TYPE1.replace(b"*23", b"")
AIVDM_WRONG_CHECKSUM = AIVDM_TYPE1.replace(b"*23", b"*24")

ENVELOPE_PARSERS = [OneShotParser, StreamingParser]
SOURCE_MODES = ["one_shot", "streaming"]


def test_the_fixtures_differ_only_in_the_checksum() -> None:
    assert GGA_NO_CHECKSUM == GGA[:-5] + b"\r\n"
    assert GGA_WRONG_CHECKSUM == GGA[:-4] + b"48\r\n"
    assert AIVDM_NO_CHECKSUM == AIVDM_TYPE1[:-5] + b"\r\n"
    assert AIVDM_WRONG_CHECKSUM == AIVDM_TYPE1[:-4] + b"24\r\n"


def test_checksum_policy_has_two_values() -> None:
    assert ChecksumPolicy.REQUIRED != ChecksumPolicy.OPTIONAL
    assert ChecksumPolicy.REQUIRED == ChecksumPolicy.REQUIRED
    assert (int(ChecksumPolicy.REQUIRED), int(ChecksumPolicy.OPTIONAL)) == (0, 1)
    assert len({ChecksumPolicy.REQUIRED, ChecksumPolicy.OPTIONAL}) == 2
    assert repr(ChecksumPolicy.OPTIONAL) == "ChecksumPolicy.OPTIONAL"


@pytest.mark.parametrize("parser_class", ENVELOPE_PARSERS)
def test_an_envelope_parser_requires_the_checksum_by_default(
    parser_class: type[OneShotParser] | type[StreamingParser],
) -> None:
    p = parser_class()
    p.feed(GGA_NO_CHECKSUM)

    with pytest.raises(EnvelopeError) as raised:
        p.next_sentence()
    assert raised.value.variant == "missing_checksum_delimiter"


@pytest.mark.parametrize("parser_class", ENVELOPE_PARSERS)
def test_an_envelope_parser_built_with_required_requires_the_checksum(
    parser_class: type[OneShotParser] | type[StreamingParser],
) -> None:
    p = parser_class(checksum=ChecksumPolicy.REQUIRED)
    p.feed(GGA_NO_CHECKSUM)

    with pytest.raises(EnvelopeError) as raised:
        p.next_sentence()
    assert raised.value.variant == "missing_checksum_delimiter"


@pytest.mark.parametrize("parser_class", ENVELOPE_PARSERS)
def test_an_optional_checksum_yields_a_sentence_that_has_none(
    parser_class: type[OneShotParser] | type[StreamingParser],
) -> None:
    p = parser_class(checksum=ChecksumPolicy.OPTIONAL)
    p.feed(GGA_NO_CHECKSUM)

    s = p.next_sentence()

    assert isinstance(s, RawSentence)
    assert s.checksum_ok is False
    assert s.raw == GGA_NO_CHECKSUM.rstrip(b"\r\n")
    assert s.sentence_type == "GGA"
    assert len(s.fields) == 14
    assert s.as_dict()["checksum_ok"] is False
    mirror = to_dataclass(s)
    assert isinstance(mirror, RawSentenceMirror)
    assert mirror.checksum_ok is False


@pytest.mark.parametrize("parser_class", ENVELOPE_PARSERS)
def test_an_optional_checksum_checks_the_one_a_sentence_has(
    parser_class: type[OneShotParser] | type[StreamingParser],
) -> None:
    p = parser_class(checksum=ChecksumPolicy.OPTIONAL)

    p.feed(GGA)
    s = p.next_sentence()
    assert s is not None
    assert s.checksum_ok is True

    p.feed(GGA_WRONG_CHECKSUM)
    with pytest.raises(EnvelopeError) as raised:
        p.next_sentence()
    assert raised.value.variant == "checksum_mismatch"


@pytest.mark.parametrize("parser_class", ENVELOPE_PARSERS)
def test_next_line_follows_the_checksum_policy(
    parser_class: type[OneShotParser] | type[StreamingParser],
) -> None:
    p = parser_class(checksum=ChecksumPolicy.OPTIONAL)
    p.feed(GGA_NO_CHECKSUM)

    line = p.next_line()

    assert isinstance(line, RawSentence)
    assert line.checksum_ok is False


def test_the_checksum_policy_is_a_keyword_argument_of_an_envelope_parser() -> None:
    with pytest.raises(TypeError, match="positional argument"):
        OneShotParser(ChecksumPolicy.OPTIONAL)  # type: ignore[call-arg]
    with pytest.raises(TypeError, match="positional argument"):
        StreamingParser(4096, ChecksumPolicy.OPTIONAL)  # type: ignore[call-arg]


@pytest.mark.parametrize("source_mode", SOURCE_MODES)
def test_the_checksum_policy_is_a_keyword_argument_of_a_typed_parser(
    source_mode: str,
) -> None:
    # One more positional argument than each constructor takes.
    ais_arguments = (None, None) if source_mode == "one_shot" else (None, None, 65_536)
    nmea_arguments = (None,) if source_mode == "one_shot" else (None, 65_536)

    with pytest.raises(TypeError, match="positional argument"):
        getattr(AisParser, source_mode)(*ais_arguments, ChecksumPolicy.OPTIONAL)
    with pytest.raises(TypeError, match="positional argument"):
        getattr(Nmea0183Parser, source_mode)(*nmea_arguments, ChecksumPolicy.OPTIONAL)


def test_the_checksum_policy_and_the_iteration_are_two_choices() -> None:
    stream = GGA_NO_CHECKSUM + GGA_WRONG_CHECKSUM + GGA

    # The checksum policy says what the parser yields.
    required = StreamingParser()
    required.feed(stream)
    assert [s.checksum_ok for s in required] == [True]
    optional = StreamingParser(checksum=ChecksumPolicy.OPTIONAL)
    optional.feed(stream)
    assert [s.checksum_ok for s in optional] == [False, True]

    # The iteration says what happens to a failure: lenient iteration
    # skipped the mismatch above, and strict iteration raises it.
    strict = StreamingParser(checksum=ChecksumPolicy.OPTIONAL)
    strict.feed(stream)
    sentences = strict.iter(strict=True)
    assert next(sentences).checksum_ok is False
    with pytest.raises(EnvelopeError) as raised:
        next(sentences)
    assert raised.value.variant == "checksum_mismatch"


def test_parse_and_parse_line_require_the_checksum() -> None:
    for read in (parse, parse_line):
        with pytest.raises(EnvelopeError) as raised:
            read(GGA_NO_CHECKSUM)
        assert raised.value.variant == "missing_checksum_delimiter"


@pytest.mark.parametrize("source_mode", SOURCE_MODES)
def test_an_ais_parser_takes_the_checksum_policy(source_mode: str) -> None:
    # An AIS parser raises an `AisError` whose cause is the `EnvelopeError`.
    required = getattr(AisParser, source_mode)()
    required.feed(AIVDM_NO_CHECKSUM)
    with pytest.raises(AisError, match="envelope error: sentence is missing") as raised:
        required.next_message()
    cause = raised.value.__cause__
    assert isinstance(cause, EnvelopeError)
    assert cause.variant == "missing_checksum_delimiter"

    optional = getattr(AisParser, source_mode)(checksum=ChecksumPolicy.OPTIONAL)
    optional.feed(AIVDM_NO_CHECKSUM)
    message = optional.next_message()
    assert message is not None
    assert isinstance(message.body, PositionReportA)
    assert message.body.mmsi == 244708736

    # A checksum that is there must match all the same.
    optional.feed(AIVDM_WRONG_CHECKSUM)
    with pytest.raises(AisError, match="envelope error: checksum mismatch") as raised:
        optional.next_message()
    cause = raised.value.__cause__
    assert isinstance(cause, EnvelopeError)
    assert cause.variant == "checksum_mismatch"


@pytest.mark.parametrize("source_mode", SOURCE_MODES)
def test_the_tagged_pull_decodes_a_sentence_of_a_tag_block_group_with_no_checksum(
    source_mode: str,
) -> None:
    p = getattr(AisParser, source_mode)(checksum=ChecksumPolicy.OPTIONAL)
    p.feed(_tag_block(b"g:1-1-7,s:r1") + AIVDM_NO_CHECKSUM)

    tagged = p.next_tagged_message()

    assert tagged is not None
    assert isinstance(tagged.message.body, PositionReportA)
    assert tagged.tag_blocks.source == b"r1"


@pytest.mark.parametrize("source_mode", SOURCE_MODES)
def test_an_nmea_parser_takes_the_checksum_policy(source_mode: str) -> None:
    required = getattr(Nmea0183Parser, source_mode)()
    required.feed(GGA_NO_CHECKSUM)
    with pytest.raises(EnvelopeError) as raised:
        required.next_message()
    assert raised.value.variant == "missing_checksum_delimiter"

    optional = getattr(Nmea0183Parser, source_mode)(checksum=ChecksumPolicy.OPTIONAL)
    optional.feed(GGA_NO_CHECKSUM)
    message = optional.next_message()
    assert isinstance(message, Gga)
    assert message.talker == b"GP"

    # A checksum that is there must match all the same.
    optional.feed(GGA_WRONG_CHECKSUM)
    with pytest.raises(EnvelopeError) as raised:
        optional.next_message()
    assert raised.value.variant == "checksum_mismatch"


def test_a_tag_block_group_gives_back_a_sentence_yielded_with_no_checksum() -> None:
    p = StreamingParser(checksum=ChecksumPolicy.OPTIONAL)
    p.feed(_tag_block(b"g:1-2-7,s:r1") + GGA)
    p.feed(_tag_block(b"g:2-2-7") + GGA_NO_CHECKSUM)
    assembler = TagBlockGroupAssembler()

    first = p.next_line()
    second = p.next_line()
    assert first is not None and second is not None
    assert isinstance(assembler.feed(first), Grouped.Held)
    answer = assembler.feed(second)

    assert isinstance(answer, Grouped.Complete)
    assert answer.group.lines == (first, second)
    last = answer.group.lines[1]
    assert isinstance(last, RawSentence)
    assert last.checksum_ok is False
