"""Each public stub exports the same names as the runtime module beside it."""

import ast
import importlib
import inspect
import re
import typing
from collections.abc import Iterator
from pathlib import Path

import pytest

import marlin

PACKAGE_DIR = Path(marlin.__file__).parent


def stubbed_modules() -> list[str]:
    """Every package under `marlin` with an `__init__.pyi` beside it."""
    names = []
    for stub_path in PACKAGE_DIR.rglob("__init__.pyi"):
        parts = stub_path.parent.relative_to(PACKAGE_DIR.parent).parts
        names.append(".".join(parts))
    return sorted(names)


STUBBED_MODULES = stubbed_modules()

# The stub docstrings that do not say what the runtime ones say, each
# keyed by its module and its `documented_in_stub` key. The set only
# shrinks: a new stub docstring agrees from the start, and an entry
# leaves when the two are made to agree.
KNOWN_DOCSTRING_DRIFT = frozenset(
    {
        "marlin.ais.NavStatus",
        "marlin.ais.ManoeuvreIndicator",
        "marlin.ais.TurnDirection",
        "marlin.ais.PositioningStatus",
        "marlin.ais.AltitudeSensor",
        "marlin.ais.TransmitPower",
        "marlin.ais.VdesCapabilities",
        "marlin.ais.AtonType",
        "marlin.ais.EpfdType",
        "marlin.ais.ShipCategory",
        "marlin.ais.HazardCategory",
        "marlin.ais.ShipSubtype",
        "marlin.ais.ShipType",
        "marlin.ais.Dimensions",
        "marlin.ais.Eta",
        "marlin.ais.ManufacturerId",
        "marlin.ais.RateOfTurn",
        "marlin.ais.Timestamp",
        "marlin.ais.Type24BExtent",
        "marlin.ais.PositionReportA",
        "marlin.ais.StaticAndVoyageA",
        "marlin.ais.SarAircraftPositionReport",
        "marlin.ais.PositionReportB",
        "marlin.ais.ExtendedPositionReportB",
        "marlin.ais.AidToNavigationReport",
        "marlin.ais.StaticDataB24B",
        "marlin.envelope.Grouping",
        "marlin.envelope.TagBlock",
        "marlin.envelope.TagBlock.grouping",
        "marlin.envelope.TagBlocks",
        "marlin.envelope.TagBlocks.grouping",
        "marlin.envelope.OneShotParser.next_line",
        "marlin.envelope.StreamingParser.next_line",
        "marlin.envelope.TagBlockGroup",
        "marlin.envelope.Grouped",
        "marlin.envelope.TagBlockGroupAssembler",
        "marlin.envelope.TagBlockGroupAssembler.feed",
        "marlin.envelope.TagBlockGroupAssembler.tick",
        "marlin.envelope.TagBlockGroupAssembler.take_discard",
        "marlin.field.FieldState",
        "marlin.klv.KlvEncodeError",
        "marlin.klv.St0601",
        "marlin.klv.TagInfo",
        "marlin.klv.packets",
        "marlin.nmea.GgaFixQuality",
    }
)


def parse_stub(module_name: str) -> ast.Module:
    module = importlib.import_module(module_name)
    assert module.__file__ is not None
    stub_path = Path(module.__file__).with_suffix(".pyi")
    return ast.parse(stub_path.read_text(encoding="utf-8"))


def stub_all(stub: ast.Module) -> list[str]:
    """Read the literal `__all__ = [...]` list out of a parsed `.pyi`."""
    for node in stub.body:
        if not isinstance(node, ast.Assign):
            continue
        targets = [t.id for t in node.targets if isinstance(t, ast.Name)]
        if targets == ["__all__"]:
            names = ast.literal_eval(node.value)
            assert isinstance(names, list)
            return names
    raise AssertionError("stub has no `__all__ = [...]`")


def stub_alias_members(stub: ast.Module) -> dict[str, set[str]]:
    """Map each `Name: TypeAlias = Union[...]` / `Literal[...]` to its members.

    A `Union` member is a class name; a `Literal` member is its value.
    """
    aliases = {}
    for node in stub.body:
        if not (
            isinstance(node, ast.AnnAssign)
            and isinstance(node.target, ast.Name)
            and isinstance(node.annotation, ast.Name)
            and node.annotation.id == "TypeAlias"
        ):
            continue
        assert isinstance(node.value, ast.Subscript), node.target.id
        members = node.value.slice
        elements = members.elts if isinstance(members, ast.Tuple) else [members]
        aliases[node.target.id] = {
            e.id if isinstance(e, ast.Name) else ast.literal_eval(e) for e in elements
        }
    return aliases


def stub_classes(stub: ast.Module) -> list[str]:
    """The name of each class a stub declares at its top level."""
    return [node.name for node in stub.body if isinstance(node, ast.ClassDef)]


def stub_nested_class_docstrings(stub: ast.Module) -> dict[str, str | None]:
    """Map each class nested in a stub class to its docstring, if any.

    The key is dotted (`Timestamp.Second`). These are the variant classes
    of the sum types.
    """
    docstrings = {}
    for outer in stub.body:
        if not isinstance(outer, ast.ClassDef):
            continue
        for inner in outer.body:
            if isinstance(inner, ast.ClassDef):
                docstrings[f"{outer.name}.{inner.name}"] = ast.get_docstring(inner)
    return docstrings


def runtime_nested_class_docstrings(module_name: str) -> dict[str, str | None]:
    """Map each class nested in a public class of a module to its `__doc__`."""
    module = importlib.import_module(module_name)
    docstrings = {}
    for outer_name in module.__all__:
        outer = getattr(module, outer_name)
        if not isinstance(outer, type):
            continue
        for inner_name, inner in vars(outer).items():
            if isinstance(inner, type):
                docstrings[f"{outer_name}.{inner_name}"] = inner.__doc__
    return docstrings


def documented_in_stub(stub: ast.Module | ast.ClassDef, prefix: str = "") -> dict[str, str]:
    """Map each class, function, method and property a stub documents to its docstring.

    At every depth, so the variant classes and their members are here.
    The key is dotted (`TagBlock`, `TagBlock.grouping`, `Timestamp.Second`).
    """
    docstrings: dict[str, str] = {}
    for node in stub.body:
        if not isinstance(node, (ast.ClassDef, ast.FunctionDef)):
            continue
        key = f"{prefix}{node.name}"
        docstring = ast.get_docstring(node)
        if docstring is not None:
            # A setter shares the key of its getter, and the runtime has
            # one docstring for the two: a stub documents the getter.
            assert key not in docstrings, key
            docstrings[key] = docstring
        if isinstance(node, ast.ClassDef):
            docstrings.update(documented_in_stub(node, f"{key}."))
    return docstrings


def documented_at_runtime(module_name: str, dotted: str) -> str | None:
    """The `__doc__` the runtime has for a `documented_in_stub` key.

    `None` for a name its owner only inherits: the docstring found there
    would be that of the base class.
    """
    owner: typing.Any = importlib.import_module(module_name)
    for name in dotted.split("."):
        if name not in vars(owner):
            return None
        owner = getattr(owner, name)
    docstring: str | None = owner.__doc__
    return docstring


def paragraphs(docstring: str) -> list[list[str]]:
    """A docstring as the words of each of its paragraphs.

    The line wrap and the indent do not count; a paragraph break does.
    """
    return [block.split() for block in re.split(r"\n\s*\n", docstring.strip())]


def stub_defaulted_parameters(
    stub: ast.Module | ast.ClassDef, prefix: str = ""
) -> Iterator[tuple[str, ast.arg, ast.expr]]:
    """Each parameter a stub gives a default: its key, itself and the default.

    The key is dotted (`AisParser.one_shot.clock`, `packets.strict`); a
    constructor is `__new__`.
    """
    for node in stub.body:
        if isinstance(node, ast.ClassDef):
            yield from stub_defaulted_parameters(node, f"{prefix}{node.name}.")
        elif isinstance(node, ast.FunctionDef):
            positional = node.args.posonlyargs + node.args.args
            last_positional = positional[len(positional) - len(node.args.defaults) :]
            pairs = [
                *zip(last_positional, node.args.defaults),
                *zip(node.args.kwonlyargs, node.args.kw_defaults),
            ]
            for parameter, default in pairs:
                if default is not None:
                    yield f"{prefix}{node.name}.{parameter.arg}", parameter, default


def stub_parameter_defaults(stub: ast.Module) -> dict[str, str]:
    """Map each parameter a stub gives a default to that default as written."""
    defaults = {}
    for key, _, default in stub_defaulted_parameters(stub):
        # Two `@overload`s would share a key, and the runtime shows one
        # signature for both.
        assert key not in defaults, key
        defaults[key] = ast.unparse(default)
    return defaults


def runtime_parameter_default(module_name: str, dotted: str) -> object:
    """The default the runtime signature shows for a parameter, keyed as above."""
    *owner_path, function_name, parameter = dotted.split(".")
    owner: typing.Any = importlib.import_module(module_name)
    for name in owner_path:
        owner = getattr(owner, name)
    # pyo3 puts the signature of a constructor on the class.
    function = owner if function_name == "__new__" else getattr(owner, function_name)
    return inspect.signature(function).parameters[parameter].default


def test_the_glob_finds_every_public_stub() -> None:
    assert set(STUBBED_MODULES) >= {
        "marlin",
        "marlin.ais",
        "marlin.nmea",
        "marlin.envelope",
        "marlin.klv",
    }


@pytest.mark.parametrize("module_name", STUBBED_MODULES)
def test_stub_all_matches_runtime_all(module_name: str) -> None:
    module = importlib.import_module(module_name)

    assert set(stub_all(parse_stub(module_name))) == set(module.__all__)


@pytest.mark.parametrize("module_name", STUBBED_MODULES)
def test_the_runtime_has_every_class_a_stub_declares(module_name: str) -> None:
    # stubtest says nothing about a private class that a stub declares and
    # the runtime lacks, so nothing else holds such a class to the runtime.
    module = importlib.import_module(module_name)

    for name in stub_classes(parse_stub(module_name)):
        assert isinstance(getattr(module, name, None), type), name


@pytest.mark.parametrize("module_name", STUBBED_MODULES)
def test_stub_type_aliases_match_runtime_aliases(module_name: str) -> None:
    module = importlib.import_module(module_name)

    for alias, stub_members in stub_alias_members(parse_stub(module_name)).items():
        runtime_members = {
            m.__name__ if isinstance(m, type) else m
            for m in typing.get_args(getattr(module, alias))
        }
        assert runtime_members == stub_members, alias


def test_the_runtime_has_the_variant_classes() -> None:
    # Guards the test below against passing on no classes at all.
    assert runtime_nested_class_docstrings("marlin.field").keys() == {
        "FieldState.Value",
        "FieldState.AtLeast",
        "FieldState.NotAvailable",
        "FieldState.SenderError",
        "FieldState.Invalid",
    }
    assert runtime_nested_class_docstrings("marlin.ais").keys() == {
        "RateOfTurn.DegPerMin",
        "RateOfTurn.NoIndicator",
        "Timestamp.Second",
        "Timestamp.PositioningStatus",
        "Type24BExtent.Dimensions",
        "Type24BExtent.MothershipMmsi",
    }


@pytest.mark.parametrize("module_name", STUBBED_MODULES)
def test_a_variant_class_has_its_stub_docstring_at_runtime(module_name: str) -> None:
    # The pyo3 macros give a variant class no docstring; the bindings set
    # it when they register the class. Compared from the runtime, so a
    # variant class with no docstring, or with none in the stub, fails.
    runtime = runtime_nested_class_docstrings(module_name)
    stub = stub_nested_class_docstrings(parse_stub(module_name))

    assert runtime.keys() == stub.keys()
    for dotted, runtime_docstring in runtime.items():
        assert runtime_docstring, dotted
        assert runtime_docstring == stub[dotted], dotted


def test_the_paragraphs_of_a_docstring_keep_its_words_and_its_breaks() -> None:
    # The comparison of the test below: with the known set empty, nothing
    # else shows that it tells two docstrings apart.
    wrapped = "One two\n    three.\n\n    Four."

    assert paragraphs(wrapped) == [["One", "two", "three."], ["Four."]]
    assert paragraphs(wrapped) == paragraphs("One two three.\n\nFour.")
    assert paragraphs(wrapped) != paragraphs("One two three. Four.")
    assert paragraphs(wrapped) != paragraphs("One two three.\n\nFive.")


def test_the_stub_docstrings_are_read() -> None:
    # Guards the test below against passing on no docstring of a kind: a
    # class, a property, a variant class, a function.
    ais = documented_in_stub(parse_stub("marlin.ais"))

    assert {"DiscardedPartial", "DiscardedPartial.fragments", "Timestamp.Second"} <= ais.keys()
    assert "packets" in documented_in_stub(parse_stub("marlin.klv"))


def test_the_stub_docstrings_that_differ_from_the_runtime_are_the_known_ones() -> None:
    # Word for word and paragraph for paragraph. A name the set lacks is
    # a stub docstring that has drifted, or a new one that never agreed.
    # A name only the set has is an entry to remove: its stub agrees now,
    # or documents nothing any more.
    differing = set()
    for module_name in STUBBED_MODULES:
        for dotted, in_stub in documented_in_stub(parse_stub(module_name)).items():
            at_runtime = documented_at_runtime(module_name, dotted)
            if at_runtime is None or paragraphs(at_runtime) != paragraphs(in_stub):
                differing.add(f"{module_name}.{dotted}")

    assert differing == KNOWN_DOCSTRING_DRIFT


def test_the_stub_and_the_runtime_defaults_are_read() -> None:
    # Guards the test below against passing on no parameter at all, and on
    # a runtime default that reads as `...` whatever it is.
    module_name = "marlin.envelope"
    stub = stub_parameter_defaults(parse_stub(module_name))

    assert stub["OneShotParser.__new__.checksum"] == "..."
    assert stub["OneShotParser.iter.strict"] == "False"
    assert (
        runtime_parameter_default(module_name, "OneShotParser.__new__.checksum") is ...
    )
    assert runtime_parameter_default(module_name, "OneShotParser.iter.strict") is False
    # A literal default of a constructor, which is read from the class.
    timeout_ms = "TagBlockGroupAssembler.__new__.timeout_ms"
    assert stub[timeout_ms] == "None"
    assert runtime_parameter_default(module_name, timeout_ms) is None


@pytest.mark.parametrize("module_name", STUBBED_MODULES)
def test_a_stub_elides_a_default_only_where_the_runtime_does(module_name: str) -> None:
    # stubtest compares a literal default with the runtime's and accepts
    # `= ...` over any default, so nothing else keeps a default the runtime
    # shows from being written `= ...`. The runtime shows `...` for a
    # default pyo3 cannot render, which is an enum member.
    stub = stub_parameter_defaults(parse_stub(module_name))

    for dotted, written in stub.items():
        if written == "...":
            assert runtime_parameter_default(module_name, dotted) is ..., dotted


@pytest.mark.parametrize("module_name", STUBBED_MODULES)
def test_a_stub_elides_no_default_of_an_int_parameter(module_name: str) -> None:
    # pyo3 renders a default written as a Rust constant as `...` too, and
    # stubtest then takes nothing but `= ...` from the stub. A default
    # limit is written as a number in the pyo3 signature, held to its
    # constant by a `const` assert in the constructor, so `help()` and the
    # stub show it.
    stub = parse_stub(module_name)

    for dotted, parameter, default in stub_defaulted_parameters(stub):
        if ast.unparse(default) == "...":
            assert parameter.annotation is not None, dotted
            annotation = ast.unparse(parameter.annotation)
            assert not re.search(r"\bint\b", annotation), dotted


def test_a_class_docstring_names_the_enum_default_of_its_constructor() -> None:
    # The signature shows `...` for a default that is an enum member, so
    # the class docstring is where a reader finds which member. A class
    # built with no argument has the default, and the `repr()` of a member
    # is `Class.MEMBER`, which the docstring writes between backticks: a
    # member whose name starts another's is not taken for it.
    module_name = "marlin.ais"
    module = importlib.import_module(module_name)
    stub = parse_stub(module_name)
    stub_docstrings = {
        node.name: ast.get_docstring(node)
        for node in stub.body
        if isinstance(node, ast.ClassDef)
    }

    checked = []
    for dotted, written in stub_parameter_defaults(stub).items():
        *owner_path, function_name, parameter = dotted.split(".")
        if written != "..." or function_name != "__new__":
            continue
        # No variant class has an enum default: the owner is one class.
        (class_name,) = owner_path
        cls: typing.Any = getattr(module, class_name)
        member = f"`{getattr(cls(), parameter)!r}`"
        assert member in (cls.__doc__ or ""), dotted
        assert member in (stub_docstrings[class_name] or ""), dotted
        checked.append(dotted)

    # Guards the loop against passing on no parameter at all.
    assert "PositionReportA.__new__.transmit_power" in checked
