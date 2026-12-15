"""No binding class carries a Rust name, and an iterator class is named
for what it yields."""

import types
from collections.abc import Iterator

import pytest

from marlin import _core
from marlin.ais import AisParser
from marlin.envelope import OneShotParser, StreamingParser
from marlin.klv import packets
from marlin.nmea import Nmea0183Parser


@pytest.mark.parametrize(
    ("iterator", "name"),
    [
        (iter(OneShotParser()), "RawSentenceIterator"),
        (StreamingParser().iter(strict=True), "RawSentenceIterator"),
        (OneShotParser().lines(), "LineIterator"),
        (iter(Nmea0183Parser.one_shot()), "Nmea0183MessageIterator"),
        (iter(AisParser.one_shot()), "AisMessageIterator"),
        (AisParser.one_shot().tagged(), "TaggedAisMessageIterator"),
        (packets(b""), "PacketIterator"),
    ],
)
def test_an_iterator_class_is_named_for_what_it_yields(
    iterator: Iterator[object], name: str
) -> None:
    assert type(iterator).__name__ == name


def test_no_binding_class_carries_a_rust_name() -> None:
    # A `#[pyclass]` with no `name =` takes the name of its Rust struct,
    # and each of those starts with `Py`.
    modules = [_core, *(m for m in vars(_core).values() if isinstance(m, types.ModuleType))]
    classes = [c for module in modules for c in vars(module).values() if isinstance(c, type)]

    assert AisParser in classes
    assert [c.__name__ for c in classes if c.__name__.startswith("Py")] == []
