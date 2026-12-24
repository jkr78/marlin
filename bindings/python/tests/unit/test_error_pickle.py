"""An error of the bindings pickles, with the attributes it carries.

A worker process of `multiprocessing` or of `concurrent.futures` hands
an exception back to its parent by pickling it. `pickle` imports the
class by its `__module__` and its name, then gives the copy the
attributes of the original.

No test here pickles a raised `PartialDiscardedError` or
`GroupDiscardedError`. One that the bindings raise carries a binding class, `partial` or
`group`, and no binding class pickles.
"""

from __future__ import annotations

import pickle
from collections.abc import Callable

import pytest

from marlin import MarlinError
from marlin.ais import GroupDiscardedError, PartialDiscardedError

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


PICKLABLE = [
    row for row in ROWS if row[0] not in (PartialDiscardedError, GroupDiscardedError)
]


@pytest.mark.parametrize(
    ("error_class", "variant", "raise_it"),
    PICKLABLE,
    ids=[f"{error_class.__name__}-{variant}" for error_class, variant, _ in PICKLABLE],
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
