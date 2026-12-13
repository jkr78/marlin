"""Type stubs for marlin.envelope — raw NMEA sentence parsing."""

from __future__ import annotations

import builtins
from collections.abc import Iterator
from types import TracebackType
from typing import Literal, Union, final

from typing_extensions import TypeAlias

from .. import MarlinError

class EnvelopeError(MarlinError):
    variant: Literal[
        "missing_start_delimiter",
        "missing_checksum_delimiter",
        "invalid_checksum_digits",
        "checksum_mismatch",
        "invalid_utf8_in_sentence_type",
        "talker_too_short",
        "malformed_tag_block",
        "buffer_overflow",
    ]

@final
class TagBlock:
    """One NMEA 4.10 TAG block, as a `TagBlocks` yields it. `content` is
    what stands between the opening backslash and the `*` of its checksum,
    and `checksum_ok` says whether that checksum matched; a mismatch never
    rejects the sentence. `source` is the last `s:` field as sent,
    `unix_time` the last `c:` field (seconds or milliseconds, `None` unless
    it is a whole number below 2**64), and `fields` every `(code, value)`
    pair in the order sent. Two TAG blocks are equal when they have the
    same content and the same checksum status."""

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
    def __repr__(self) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __hash__(self) -> int: ...

@final
class TagBlocks:
    """A TAG block run: the TAG blocks that stood one after another before
    a sentence, or with no sentence after them, as `TagBlock` objects in
    the order sent. Empty for a sentence that had no TAG block. It has a
    length, takes an integer index (one below zero counts from the end),
    and can be iterated, reversed and searched with `in`. It takes no
    slice: `tuple(run)` gives a tuple.

    `bytes` is the TAG block run as sent. `source` and `unix_time` take the
    last `s:` and `c:` of it, and `fields` has the pairs of every TAG
    block. A relay adds its TAG block last, so on a relayed sentence
    `source` is the relay's and the receiver that heard the message is
    `run[0].source`. `checksums_ok` says whether the checksum of every TAG
    block matched. Two TAG block runs are equal when they were sent as the
    same bytes."""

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

@final
class _EnvelopeIterator:
    def __iter__(self) -> _EnvelopeIterator: ...
    def __next__(self) -> RawSentence: ...

# What `next_line()`, `lines()` and `parse_line()` yield: a sentence, or a
# lone TAG block run.
Line: TypeAlias = Union[RawSentence, TagBlocks]

@final
class _LineIterator:
    def __iter__(self) -> _LineIterator: ...
    def __next__(self) -> Line: ...

@final
class OneShotParser:
    def __new__(cls) -> OneShotParser: ...
    def feed(self, data: bytes) -> None: ...
    def next_sentence(self) -> RawSentence | None: ...
    def next_line(self) -> Line | None:
        """The next line: a sentence, or a `TagBlocks` for a lone TAG block
        run, which `next_sentence` does not return. `None` when there is
        nothing to yield."""
    def lines(self, strict: bool = ...) -> _LineIterator:
        """Iterate over the lines: each sentence, and each lone TAG block run
        as a `TagBlocks`. Lenient iteration, the default, skips a
        `MarlinError` and raises any other exception. Strict iteration
        (`strict=True`) raises the `MarlinError` too."""
    def __iter__(self) -> _EnvelopeIterator: ...
    def iter(self, strict: bool = ...) -> _EnvelopeIterator:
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
    def __new__(cls, max_size: int = ...) -> StreamingParser: ...
    def feed(self, data: bytes) -> None: ...
    def clear(self) -> int: ...
    def next_sentence(self) -> RawSentence | None: ...
    def next_line(self) -> Line | None:
        """The next line: a sentence, or a `TagBlocks` for a lone TAG block
        run, which `next_sentence` does not return. `None` when there is
        nothing to yield."""
    def lines(self, strict: bool = ...) -> _LineIterator:
        """Iterate over the lines: each sentence, and each lone TAG block run
        as a `TagBlocks`. Lenient iteration, the default, skips a
        `MarlinError` and raises any other exception. Strict iteration
        (`strict=True`) raises the `MarlinError` too."""
    def __iter__(self) -> _EnvelopeIterator: ...
    def iter(self, strict: bool = ...) -> _EnvelopeIterator:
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
