"""No binding class carries a Rust name, an iterator class is named for
what it yields, and an error class has the name and the module it is
exported under."""

import importlib
import types
from collections.abc import Iterator

import pytest

from marlin import MarlinError, _core
from marlin.ais import AisParser
from marlin.envelope import OneShotParser, StreamingParser
from marlin.klv import packets
from marlin.nmea import Nmea0183Parser

from .test_stub_agreement import STUBBED_MODULES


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


def exported_errors() -> dict[str, type[MarlinError]]:
    """Each error class of the bindings, under the path a caller imports.

    Fails for no class at all, and for a class that no module exports.
    """
    errors = {
        c for c in vars(_core).values() if isinstance(c, type) and issubclass(c, MarlinError)
    }
    exported = {}
    for module_name in STUBBED_MODULES:
        module = importlib.import_module(module_name)
        for name in module.__all__:
            value = getattr(module, name)
            if isinstance(value, type) and value in errors:
                exported[f"{module_name}.{name}"] = value

    assert MarlinError in errors
    assert set(exported.values()) == errors
    return exported


def test_an_error_class_has_the_name_it_is_exported_under() -> None:
    # A log or a `repr()` prints `__name__` alone, so it is the name a
    # caller imports, never another one the class was created under.
    exported = exported_errors()

    assert {path: error.__name__ for path, error in exported.items()} == {
        path: path.rpartition(".")[2] for path in exported
    }


def test_an_error_class_names_the_module_it_is_exported_from() -> None:
    # A traceback prints `__module__` before the name, and `pickle` imports
    # the class by the two. The extension module, `_core`, is neither a
    # name a caller knows nor one that an import finds.
    exported = exported_errors()

    assert {path: f"{error.__module__}.{error.__qualname__}" for path, error in exported.items()} == {
        path: path for path in exported
    }
