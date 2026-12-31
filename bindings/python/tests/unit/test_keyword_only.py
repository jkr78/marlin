"""A binding class that can gain a field takes its fields by keyword only.

That holds for the constructor and for every static factory of a public
binding class unless it is listed here as one that takes positional
arguments, so a new class is held to it the day it is exported. A
dataclass mirror follows its binding class, whether or not that class
has a constructor.
"""

from __future__ import annotations

import dataclasses
import inspect
from collections.abc import Callable

import pytest

from .test_dataclass_agreement import (
    MIRROR_QUALNAMES,
    binding_classes,
    binding_qualname,
    is_variant_class,
    mirror_classes,
)
from .test_equality import public_classes

# What takes positional arguments, and why: a class by its name, for its
# constructor, and a static factory as `Class.factory`.
POSITIONAL = {
    "UtcTime": "a value type: a time of day is its hour, minute, second and millisecond",
    "UtcDate": "a value type: a date is its day, month and year",
    "Dimensions": "a value type: the four distances from the reference point to the hull",
    "Eta": "a value type: an ETA is its month, day, hour and minute",
    "UtcDateTime": "a value type: a date and time is its year, month, day, hour, minute and second",
    "ManufacturerId": "a value type: a mnemonic code, a unit model code and a serial number",
    "ShipType": "one code",
    "BitReader": "a tool: a payload and its length in bits",
    "PsxnLayout.from_str": "it parses one string",
    "AisParser.one_shot": "the age limit of a partial alone; the rest by keyword",
    "AisParser.streaming": "the age limit of a partial alone; the rest by keyword",
    "Nmea0183Parser.one_shot": "the decode options alone; the rest by keyword",
    "Nmea0183Parser.streaming": "the decode options alone; the rest by keyword",
}


def constructors() -> dict[str, Callable[..., object]]:
    """What builds a public binding class: the class itself where it has
    a constructor, and each of its static factories as `Class.factory`.

    A variant class is not among them: it is nested under its sum type,
    and it takes its payload in position, as its `__match_args__` says.
    """
    found: dict[str, Callable[..., object]] = {}
    for name, cls in public_classes().items():
        if "__new__" in vars(cls):
            found[name] = cls
        for attribute, member in vars(cls).items():
            if isinstance(member, staticmethod):
                found[f"{name}.{attribute}"] = getattr(cls, attribute)
    return found


def keyword_only_constructors() -> dict[str, Callable[..., object]]:
    return {name: built for name, built in constructors().items() if name not in POSITIONAL}


def positional_parameters(constructor: Callable[..., object]) -> list[str]:
    return [
        parameter.name
        for parameter in inspect.signature(constructor).parameters.values()
        if parameter.kind is not inspect.Parameter.KEYWORD_ONLY
    ]


def takes_positional_fields(mirror_qualname: str) -> bool:
    """Whether the binding class a dataclass mirror copies is a variant
    class or one of `POSITIONAL`."""
    by_qualname = {cls.__qualname__: cls for cls in binding_classes()}
    binding_class = by_qualname[binding_qualname(mirror_qualname)]
    return is_variant_class(binding_class) or binding_class.__name__ in POSITIONAL


def mirror_of(mirror_qualname: str) -> type:
    return {cls.__qualname__: cls for cls in mirror_classes()}[mirror_qualname]


KEYWORD_ONLY_MIRRORS = [name for name in MIRROR_QUALNAMES if not takes_positional_fields(name)]

# ---------- binding classes ----------


def test_the_positional_list_names_constructors_and_factories_of_public_classes() -> None:
    assert set(POSITIONAL) <= set(constructors())


@pytest.mark.parametrize("name", sorted(constructors()))
def test_a_constructor_takes_keywords_alone_unless_it_is_listed(name: str) -> None:
    positional = positional_parameters(constructors()[name])

    if name in POSITIONAL:
        assert positional, "listed as positional, and takes keywords alone"
    else:
        assert positional == []


@pytest.mark.parametrize("name", sorted(keyword_only_constructors()))
def test_a_positional_argument_raises_type_error(name: str) -> None:
    with pytest.raises(TypeError, match="takes 0 positional arguments but 1 was given"):
        keyword_only_constructors()[name](None)


# ---------- dataclass mirrors ----------


@pytest.mark.parametrize("mirror_qualname", MIRROR_QUALNAMES)
def test_a_dataclass_mirror_takes_keywords_alone_where_its_binding_class_does(
    mirror_qualname: str,
) -> None:
    mirror = mirror_of(mirror_qualname)
    # `kind` is keyword-only on a field-state mirror, which keeps it
    # out of `__match_args__`; it is no field of the wire.
    keyword_only = {f.name: f.kw_only for f in dataclasses.fields(mirror) if f.name != "kind"}

    if takes_positional_fields(mirror_qualname):
        assert not any(keyword_only.values())
    else:
        assert all(keyword_only.values())
        assert vars(mirror)["__match_args__"] == ()


@pytest.mark.parametrize("mirror_qualname", KEYWORD_ONLY_MIRRORS)
def test_a_positional_argument_to_a_dataclass_mirror_raises_type_error(
    mirror_qualname: str,
) -> None:
    with pytest.raises(TypeError, match="takes 1 positional argument but 2 were given"):
        mirror_of(mirror_qualname)(None)
