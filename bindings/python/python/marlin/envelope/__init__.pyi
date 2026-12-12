"""Type stubs for marlin.envelope — raw NMEA sentence parsing."""

from __future__ import annotations

from types import TracebackType
from typing import Literal, final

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
    def tag_block(self) -> bytes | None: ...
    @property
    def tag_block_checksum_ok(self) -> bool | None: ...
    @property
    def tag_block_source(self) -> bytes | None: ...
    @property
    def tag_block_unix_time(self) -> int | None: ...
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

@final
class OneShotParser:
    def __new__(cls) -> OneShotParser: ...
    def feed(self, data: bytes) -> None: ...
    def next_sentence(self) -> RawSentence | None: ...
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

__all__ = [
    "EnvelopeError",
    "RawSentence",
    "OneShotParser",
    "StreamingParser",
    "parse",
]
