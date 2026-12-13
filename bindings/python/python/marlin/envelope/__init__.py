"""Raw NMEA sentence parsing (any shape, typed or untyped)."""

from typing import Union

from .. import _core

EnvelopeError: type[Exception] = _core.EnvelopeError
RawSentence = _core.envelope.RawSentence
TagBlock = _core.envelope.TagBlock
TagBlocks = _core.envelope.TagBlocks
OneShotParser = _core.envelope.OneShotParser
StreamingParser = _core.envelope.StreamingParser
parse = _core.envelope.parse
parse_line = _core.envelope.parse_line

# What `next_line()`, `lines()` and `parse_line()` yield: a sentence, or a
# lone TAG block run.
Line = Union[RawSentence, TagBlocks]

__all__ = [
    "EnvelopeError",
    "Line",
    "RawSentence",
    "TagBlock",
    "TagBlocks",
    "OneShotParser",
    "StreamingParser",
    "parse",
    "parse_line",
]
