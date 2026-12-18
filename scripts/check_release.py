#!/usr/bin/env python3
"""Check the mechanical state of a `release: prepare vX.Y.Z` tree.

The workspace version is the reference. Rules:
- the bindings crate, pyproject.toml and the version test carry it
- the intra-workspace pins in [workspace.dependencies] require it
- every CHANGELOG has a `## [X.Y.Z] - yyyy-mm-dd` section directly under
  an empty `## [Unreleased]`
- with `--tag`, the tag of the release is `v` and that version

The tag run of the Python bindings workflow passes the tag it runs on, and
publishes nothing when a rule fails: the links of the page on PyPI are
pinned to `v` and the version, and an upload cannot be taken back.

Usage: scripts/check_release.py             check the tree
       scripts/check_release.py --tag NAME  check the tree and the tag NAME
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CHANGELOGS = [
    ROOT / "crates" / crate / "CHANGELOG.md"
    for crate in (
        "marlin-field",
        "marlin-nmea-envelope",
        "marlin-nmea-0183",
        "marlin-ais",
        "marlin-klv",
    )
] + [ROOT / "bindings" / "python" / "CHANGELOG.md"]


def first_match(path: Path, pattern: str) -> str:
    """The first capture group of `pattern` in `path`, or an empty string."""
    found = re.search(pattern, path.read_text(), re.MULTILINE)
    return found.group(1) if found else ""


def workspace_version() -> str:
    """The version of the workspace, or an empty string when it has none."""
    return first_match(ROOT / "Cargo.toml", r'^\[workspace\.package\]\nversion = "([^"]+)"')


def version_fields(version: str) -> list[str]:
    """Problems with the version fields that must equal `version`."""
    root = ROOT / "Cargo.toml"
    checks = {
        "Cargo.toml [workspace.dependencies] marlin-field": first_match(
            root, r'^marlin-field = \{[^}]*version = "([^"]+)"'
        ),
        "Cargo.toml [workspace.dependencies] marlin-nmea-envelope": first_match(
            root, r'^marlin-nmea-envelope = \{[^}]*version = "([^"]+)"'
        ),
        "bindings/python/Cargo.toml version": first_match(
            ROOT / "bindings/python/Cargo.toml", r'^version = "([^"]+)"'
        ),
        "bindings/python/pyproject.toml version": first_match(
            ROOT / "bindings/python/pyproject.toml", r'^version = "([^"]+)"'
        ),
        "bindings/python/tests/test_import.py __version__": first_match(
            ROOT / "bindings/python/tests/test_import.py",
            r'__version__ == "([^"]+)"',
        ),
    }
    return [
        f"{name}: {found or 'not found'}, expected {version}"
        for name, found in checks.items()
        if found != version
    ]


def changelog_sections(version: str) -> list[str]:
    """Problems with the [Unreleased] and [version] sections of each CHANGELOG."""
    problems = []
    for path in CHANGELOGS:
        text = path.read_text()
        shape = re.search(
            r"^## \[Unreleased\]\n\n## \[([^\]]+)\] - (\d{4}-\d{2}-\d{2})$",
            text,
            re.MULTILINE,
        )
        name = path.relative_to(ROOT)
        if shape is None:
            problems.append(
                f"{name}: expected an empty [Unreleased] directly above "
                f"`## [{version}] - yyyy-mm-dd`"
            )
        elif shape.group(1) != version:
            problems.append(f"{name}: first section is [{shape.group(1)}], expected [{version}]")
    return problems


def release_tag(version: str, tag: str) -> list[str]:
    """Problems with `tag`, the tag of the release: it is `v` and `version`."""
    expected = f"v{version}"
    return [] if tag == expected else [f"tag: {tag}, expected {expected}"]


def main(args: list[str]) -> int:
    tag = None
    if len(args) == 2 and args[0] == "--tag":
        tag = args[1]
    elif args:
        print(__doc__)
        return 2
    version = workspace_version()
    if not version:
        print("Cargo.toml: no [workspace.package] version", file=sys.stderr)
        return 1
    problems = version_fields(version) + changelog_sections(version)
    if tag is not None:
        problems += release_tag(version, tag)
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        return 1
    and_tag = "" if tag is None else f", and the tag is {tag}"
    print(f"release-check: every field and CHANGELOG agrees on {version}{and_tag}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
