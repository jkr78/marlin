"""Golden round-trip tests for the AIS decoder."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from marlin.ais import AisParser, RateOfTurn, Timestamp, Type24BExtent
from marlin.field import FieldState

BINDINGS = Path(__file__).parent.parent.parent
REPO_ROOT = BINDINGS.parent.parent
# Two fixture directories, each under the label its test ids carry: the
# envelope fixtures of the Rust crate, read in place as the other golden
# tests read them, and AIS-only vectors (fixtures/README.md names the
# source of each).
FIXTURE_DIRS = {
    "envelope": (
        REPO_ROOT / "crates" / "marlin-nmea-envelope" / "tests" / "fixtures"
    ),
    "ais": BINDINGS / "tests" / "fixtures" / "ais",
}
EXPECTED_DIR = Path(__file__).parent / "expected" / "ais"
EXPECTED_DIR.mkdir(parents=True, exist_ok=True)


def _is_getter(attr: Any) -> bool:
    """True for @property or PyO3's getset_descriptor/member_descriptor."""
    if isinstance(attr, property):
        return True
    return type(attr).__name__ in {"getset_descriptor", "member_descriptor"}


def _to_json_safe(obj: Any) -> Any:
    # Same shape as in test_nmea_fixtures.py, plus the three AIS sum types.
    # If you prefer de-duplication, lift to a shared module under
    # tests/golden/_util.py; two copies at ~30 lines each is acceptable.
    if obj is None:
        return None
    if isinstance(obj, (bool, int, float, str)):
        return obj
    if isinstance(obj, bytes):
        return {"__bytes__": obj.hex()}
    if isinstance(obj, (list, tuple)):
        return [_to_json_safe(x) for x in obj]
    if isinstance(obj, dict):
        return {k: _to_json_safe(v) for k, v in obj.items()}
    if isinstance(obj, FieldState):
        # A field state: the variant class, its tag and its own payload
        # fields (`value`, `bound`, `code`), not the computed accessors.
        state: dict[str, Any] = {"__class__": type(obj).__name__, "kind": obj.kind}
        for name in getattr(type(obj), "__match_args__", ()):
            state[name] = _to_json_safe(getattr(obj, name))
        return state
    if isinstance(obj, (RateOfTurn, Timestamp, Type24BExtent)):
        # A sum type in field position: the variant's qualified name and
        # its own payload fields.
        variant: dict[str, Any] = {"__class__": type(obj).__qualname__}
        for name in getattr(type(obj), "__match_args__", ()):
            variant[name] = _to_json_safe(getattr(obj, name))
        return variant
    try:
        return {"__enum__": type(obj).__name__, "value": int(obj)}
    except (TypeError, ValueError):
        pass
    cls = type(obj)
    result: dict[str, Any] = {"__class__": cls.__name__}
    for name in sorted(dir(cls)):
        if name.startswith("_"):
            continue
        attr = getattr(cls, name, None)
        if _is_getter(attr):
            result[name] = _to_json_safe(getattr(obj, name))
    return result


@pytest.mark.parametrize(
    "fixture",
    [
        pytest.param(path, id=f"{label}/{path.name}")
        for label, directory in FIXTURE_DIRS.items()
        for path in sorted(directory.glob("*.nmea"))
    ],
)
def test_ais_fixture_matches_golden(
    fixture: Path, regenerate_goldens: bool
) -> None:
    raw = fixture.read_bytes()
    # timeout_ms=None → reassembler never reads the clock; deterministic.
    parser = AisParser.streaming(timeout_ms=None)
    parser.feed(raw)
    actual = [_to_json_safe(msg) for msg in parser]

    expected_path = EXPECTED_DIR / f"{fixture.stem}.json"

    if regenerate_goldens:
        expected_path.write_text(
            json.dumps(actual, indent=2, sort_keys=True) + "\n"
        )
        return

    assert expected_path.exists(), (
        f"Missing golden file {expected_path}. "
        f"Run `just py-golden-regenerate` "
        f"(MARLIN_REGENERATE_GOLDENS=1) to create it."
    )
    expected = json.loads(expected_path.read_text())
    assert actual == expected, f"Golden mismatch for {fixture.name}"
