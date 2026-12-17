"""Raw NMEA sentence parsing (any shape, typed or untyped)."""

from typing import Literal, Union

from .. import _core

EnvelopeError: type[Exception] = _core.EnvelopeError
EnvelopeGroupError: type[Exception] = _core.EnvelopeGroupError
ChecksumPolicy = _core.envelope.ChecksumPolicy
RawSentence = _core.envelope.RawSentence
TagBlock = _core.envelope.TagBlock
TagBlocks = _core.envelope.TagBlocks
Grouping = _core.envelope.Grouping
TagBlockGroup = _core.envelope.TagBlockGroup
DiscardedGroup = _core.envelope.DiscardedGroup
Grouped = _core.envelope.Grouped
TagBlockGroupAssembler = _core.envelope.TagBlockGroupAssembler
OneShotParser = _core.envelope.OneShotParser
StreamingParser = _core.envelope.StreamingParser
parse = _core.envelope.parse
parse_line = _core.envelope.parse_line

# The `cause` of a discard record, of `DiscardedGroup` here and of
# `marlin.ais.DiscardedPartial`: why the open group or the partial was
# discarded. A later version can add a string.
DiscardCause = Literal["replaced", "timed_out", "evicted", "out_of_order"]

# What `next_line()`, `lines()` and `parse_line()` yield: a sentence, or a
# lone TAG block run.
Line = Union[RawSentence, TagBlocks]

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
