"""The fields of a dataclass mirror are named as the data properties of its binding class."""

import dataclasses
import importlib
import inspect
import types

import pytest

import marlin.dataclasses

# The converter's own list: a module missing from it is not converted at all.
BINDING_MODULES = marlin.dataclasses._BINDING_MODULES

def binding_classes() -> list[type]:
    """Every public class of the binding modules, exceptions left out.

    A nested variant class (`FieldState.Value`) counts as a class of its own:
    it is what a property holds at runtime and what the mirror is named after.
    """
    classes = []
    for module_name in BINDING_MODULES:
        module = importlib.import_module(module_name)
        for name in module.__all__:
            obj = getattr(module, name)
            if isinstance(obj, type) and not issubclass(obj, Exception):
                classes.append(obj)
                classes.extend(variant_classes(obj))
    return classes


def variant_classes(binding_class: type) -> list[type]:
    """The nested variant classes of a sum type, in attribute order."""
    return [
        obj
        for obj in vars(binding_class).values()
        if isinstance(obj, type) and issubclass(obj, binding_class)
    ]


def is_variant_class(binding_class: type) -> bool:
    """A variant class derives from its sum type; a plain binding class, from `object`."""
    return any(base is not object for base in binding_class.__bases__)


def binding_properties(binding_class: type) -> set[str]:
    """The properties of a binding class, methods left out.

    For a variant class, those are the variant's own plus the sum type's
    `kind` where it has one, as `FieldState` has; the other properties of
    the base class (`value`, `value_or_bound`) are worked out across
    states and a mirror has no field for them: the `value` of the `Value`
    mirror is the variant's own.
    """
    if is_variant_class(binding_class):
        own = {
            name
            for name, obj in vars(binding_class).items()
            if not name.startswith("_") and isinstance(obj, types.GetSetDescriptorType)
        }
        tag = {"kind"} if hasattr(binding_class, "kind") else set()
        return own | tag
    return {
        name
        for name in dir(binding_class)
        if not name.startswith("_")
        and isinstance(
            inspect.getattr_static(binding_class, name), types.GetSetDescriptorType
        )
    }


def mirror_classes() -> list[type]:
    """Every dataclass mirror: the module-level ones and those nested under
    a namespace class named after a sum type (`Type24BExtent.Dimensions`)."""
    mirrors = []
    for obj in vars(marlin.dataclasses).values():
        if not isinstance(obj, type):
            continue
        if dataclasses.is_dataclass(obj):
            mirrors.append(obj)
        else:
            mirrors.extend(
                nested
                for nested in vars(obj).values()
                if isinstance(nested, type) and dataclasses.is_dataclass(nested)
            )
    return mirrors


def binding_qualname(mirror_qualname: str) -> str:
    """The qualified name of the binding class a dataclass mirror copies.

    The FieldState mirrors are flat (`Value`), their binding classes nested.
    """
    if mirror_qualname in {"Value", "AtLeast", "NotAvailable", "SenderError", "Invalid"}:
        return f"FieldState.{mirror_qualname}"
    return mirror_qualname


MIRROR_QUALNAMES = sorted(cls.__qualname__ for cls in mirror_classes())


def test_no_binding_class_qualified_name_repeats_across_modules() -> None:
    # The converter keys on the qualified name: `Type24BExtent.Dimensions`
    # and `Dimensions` may coexist, two classes called `Dimensions` may not.
    names = [cls.__qualname__ for cls in binding_classes()]

    assert sorted(names) == sorted(set(names))


@pytest.mark.parametrize("mirror_qualname", MIRROR_QUALNAMES)
def test_dataclass_mirror_fields_are_the_binding_class_properties(mirror_qualname: str) -> None:
    by_qualname = {cls.__qualname__: cls for cls in binding_classes()}
    binding_name = binding_qualname(mirror_qualname)
    mirror = {cls.__qualname__: cls for cls in mirror_classes()}[mirror_qualname]

    assert binding_name in by_qualname, "dataclass mirror without a binding class"
    mirror_fields = {f.name for f in dataclasses.fields(mirror)}
    assert mirror_fields == binding_properties(by_qualname[binding_name])
