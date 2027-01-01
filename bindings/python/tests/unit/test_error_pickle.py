"""An error of the bindings pickles, with the attributes it carries.

A worker process of `multiprocessing` or of `concurrent.futures` hands
an exception back to its parent by pickling it. `pickle` imports the
class by its `__module__` and its name, then gives the copy the
attributes of the original.

Nothing here raises a `PartialDiscardedError` or a `GroupDiscardedError`.
One that the bindings raise carries a binding class, `partial` or
`group`, and no binding class pickles. A `PayloadBelowFloorError` has no
`variant` and carries three numbers, so it has a test of its own.
"""

from __future__ import annotations

import pickle
from collections.abc import Callable

import pytest

from marlin import MarlinError
from marlin.ais import AisParser, PayloadBelowFloorError

from .ais_vectors import aivdm
from .test_error_variants import ROWS, VariantError
from .test_iterator_names import exported_errors

ERRORS = sorted(exported_errors().values(), key=lambda error: error.__name__)


@pytest.mark.parametrize("error_class", ERRORS, ids=[error.__name__ for error in ERRORS])
def test_an_error_pickles_as_its_class_with_its_message(
    error_class: type[MarlinError],
) -> None:
    copy = pickle.loads(pickle.dumps(error_class("a message")))

    assert type(copy) is error_class
    assert copy.args == ("a message",)


@pytest.mark.parametrize(
    ("error_class", "variant", "raise_it"),
    ROWS,
    ids=[f"{error_class.__name__}-{variant}" for error_class, variant, _ in ROWS],
)
def test_a_raised_error_pickles_with_its_attributes(
    error_class: type[VariantError], variant: str, raise_it: Callable[[], object]
) -> None:
    with pytest.raises(error_class) as raised:
        raise_it()

    copy = pickle.loads(pickle.dumps(raised.value))

    assert type(copy) is error_class
    assert str(copy) == str(raised.value)
    assert vars(copy) == vars(raised.value)
    assert copy.variant == variant


def test_a_raised_payload_below_floor_error_pickles_with_its_attributes() -> None:
    # A Type 27 of 90 bits: the 96-bit gpsd sample with its last armor
    # character cut.
    parser = AisParser.streaming()
    parser.feed(aivdm(1, 1, None, "A", b"KCQ9r=hrFUnH7P0", 0))
    with pytest.raises(PayloadBelowFloorError) as raised:
        parser.next_message()

    copy = pickle.loads(pickle.dumps(raised.value))

    assert type(copy) is PayloadBelowFloorError
    assert str(copy) == str(raised.value)
    assert vars(copy) == {"msg_type": 27, "floor_bits": 96, "total_bits": 90}
