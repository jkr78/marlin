"""The rules that `scripts/check_release.py` holds a release tree to.

The suite releases in lockstep: every version field carries the version of
the workspace, and every CHANGELOG has a section for it directly under an
empty `[Unreleased]`. The tag run of the Python bindings workflow passes
its tag as well, which is `v` and that version, and publishes nothing
when the script fails.
"""

import importlib.util
import re
from pathlib import Path

import pytest

import marlin

BINDINGS = Path(__file__).parent.parent.parent
REPO_ROOT = BINDINGS.parent.parent
SCRIPT = REPO_ROOT / "scripts" / "check_release.py"
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "python-bindings.yml"

if not SCRIPT.exists() and (REPO_ROOT / "PKG-INFO").exists():
    # An sdist carries these tests and not the scripts of the repository.
    # In a checkout the script is there, and its absence is an error.
    pytest.skip("needs the scripts of the repository", allow_module_level=True)

_spec = importlib.util.spec_from_file_location("check_release", SCRIPT)
assert _spec is not None and _spec.loader is not None
check_release = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(check_release)

# The CHANGELOGs the script reads, as paths in the repository.
CHANGELOGS = [
    path.relative_to(check_release.ROOT).as_posix() for path in check_release.CHANGELOGS
]

# Each file of the tree has, above the line the script reads, one that a
# looser pattern would take for it: a version of another table, a pin in a
# comment, the version of a toolchain or of an interpreter.
ROOT_MANIFEST = """\
[package]
name = "suite"
version = "0.9.0"

[workspace.package]
version = "1.2.3"

[workspace.dependencies]
# marlin-field = { path = "crates/marlin-field", version = "0.9.0" }
# marlin-nmea-envelope = { path = "crates/marlin-nmea-envelope", version = "0.9.0" }
marlin-field = { path = "crates/marlin-field", version = "1.2.3" }
marlin-nmea-envelope = { path = "crates/marlin-nmea-envelope", version = "1.2.3" }
"""
BINDINGS_MANIFEST = """\
[package]
name = "marlin-py"
rust-version = "1.82"
version = "1.2.3"
"""
PYPROJECT = """\
[tool.mypy]
python_version = "3.10"

[project]
name = "marlin-py"
version = "1.2.3"
"""
RELEASED_CHANGELOG = """\
# Changelog

## [Unreleased]

## [1.2.3] - 2026-01-02

### Added

- A new message.

## [1.2.2] - 2025-12-01
"""


def _release_tree(monkeypatch: pytest.MonkeyPatch, root: Path) -> None:
    """Point the script at a small tree under `root`, prepared as 1.2.3."""
    files = {
        "Cargo.toml": ROOT_MANIFEST,
        "bindings/python/Cargo.toml": BINDINGS_MANIFEST,
        "bindings/python/pyproject.toml": PYPROJECT,
        "bindings/python/tests/test_import.py": 'assert marlin.__version__ == "1.2.3"\n',
        **dict.fromkeys(CHANGELOGS, RELEASED_CHANGELOG),
    }
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    monkeypatch.setattr(check_release, "ROOT", root)
    monkeypatch.setattr(check_release, "CHANGELOGS", [root / name for name in CHANGELOGS])


def _job(name: str) -> list[str]:
    """The lines of the job `name` in the workflow of the bindings."""
    jobs = WORKFLOW.read_text(encoding="utf-8").partition("\njobs:\n")[2]
    parts = re.split(r"^  ([a-z-]+):\n", jobs, flags=re.MULTILINE)
    return dict(zip(parts[1::2], parts[2::2]))[name].splitlines()


def _rewrite(path: Path, old: str, new: str) -> None:
    """Replace `old`, which `path` holds once, with `new`."""
    text = path.read_text(encoding="utf-8")
    assert text.count(old) == 1
    path.write_text(text.replace(old, new), encoding="utf-8")


def test_a_tree_whose_fields_and_changelogs_agree_has_no_problem(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _release_tree(monkeypatch, tmp_path)

    assert check_release.version_fields("1.2.3") == []
    assert check_release.changelog_sections("1.2.3") == []
    assert check_release.main([]) == 0


@pytest.mark.parametrize(
    ("file", "old", "new", "field"),
    [
        pytest.param(
            "Cargo.toml",
            'marlin-field", version = "1.2.3"',
            'marlin-field", version = "1.2.2"',
            "Cargo.toml [workspace.dependencies] marlin-field",
            id="pin of marlin-field",
        ),
        pytest.param(
            "Cargo.toml",
            'marlin-nmea-envelope", version = "1.2.3"',
            'marlin-nmea-envelope", version = "1.2.2"',
            "Cargo.toml [workspace.dependencies] marlin-nmea-envelope",
            id="pin of marlin-nmea-envelope",
        ),
        pytest.param(
            "bindings/python/Cargo.toml",
            'version = "1.2.3"',
            'version = "1.2.2"',
            "bindings/python/Cargo.toml version",
            id="bindings crate",
        ),
        pytest.param(
            "bindings/python/pyproject.toml",
            'version = "1.2.3"',
            'version = "1.2.2"',
            "bindings/python/pyproject.toml version",
            id="pyproject",
        ),
        pytest.param(
            "bindings/python/tests/test_import.py",
            '__version__ == "1.2.3"',
            '__version__ == "1.2.2"',
            "bindings/python/tests/test_import.py __version__",
            id="version test",
        ),
    ],
)
def test_a_field_that_carries_another_version_is_reported(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, file: str, old: str, new: str, field: str
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(tmp_path / file, old, new)

    assert check_release.version_fields("1.2.3") == [f"{field}: 1.2.2, expected 1.2.3"]
    assert check_release.main([]) == 1


def test_a_field_that_is_not_there_is_reported(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(tmp_path / "bindings/python/pyproject.toml", 'version = "1.2.3"\n', "")

    assert check_release.version_fields("1.2.3") == [
        "bindings/python/pyproject.toml version: not found, expected 1.2.3"
    ]


@pytest.mark.parametrize("changelog", CHANGELOGS)
def test_an_entry_under_unreleased_is_reported_in_each_changelog(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, changelog: str
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(
        tmp_path / changelog,
        "## [Unreleased]\n",
        "## [Unreleased]\n\n### Fixed\n\n- A wrong field.\n",
    )

    assert check_release.changelog_sections("1.2.3") == [
        f"{changelog}: expected an empty [Unreleased] directly above "
        "`## [1.2.3] - yyyy-mm-dd`"
    ]
    assert check_release.main([]) == 1


def test_a_first_section_of_another_version_is_reported(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(
        tmp_path / "crates/marlin-ais/CHANGELOG.md",
        "## [1.2.3] - 2026-01-02\n\n### Added\n\n- A new message.\n\n",
        "",
    )

    assert check_release.changelog_sections("1.2.3") == [
        "crates/marlin-ais/CHANGELOG.md: first section is [1.2.2], expected [1.2.3]"
    ]
    assert check_release.main([]) == 1


@pytest.mark.parametrize(
    "heading",
    [
        pytest.param("## [1.2.3]", id="no date"),
        pytest.param("## [1.2.3] - TBD", id="a word"),
        pytest.param("## [1.2.3] - 2026-1-2", id="a date of another form"),
        pytest.param("## [1.2.3] - 2026-01-02 (draft)", id="text after the date"),
    ],
)
def test_a_section_whose_heading_does_not_end_in_its_date_is_reported(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, heading: str
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(tmp_path / "crates/marlin-klv/CHANGELOG.md", "## [1.2.3] - 2026-01-02", heading)

    assert check_release.changelog_sections("1.2.3") == [
        "crates/marlin-klv/CHANGELOG.md: expected an empty [Unreleased] directly above "
        "`## [1.2.3] - yyyy-mm-dd`"
    ]


def test_a_tree_without_a_workspace_version_is_reported_as_that(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(tmp_path / "Cargo.toml", '[workspace.package]\nversion = "1.2.3"\n', "")

    assert check_release.main([]) == 1
    assert capsys.readouterr().err == "Cargo.toml: no [workspace.package] version\n"


def test_the_script_prints_each_problem_on_stderr(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(tmp_path / "bindings/python/Cargo.toml", 'version = "1.2.3"', 'version = "1.2.2"')
    _rewrite(tmp_path / "crates/marlin-ais/CHANGELOG.md", "## [Unreleased]\n\n", "")

    assert check_release.main([]) == 1
    assert capsys.readouterr().err == (
        "bindings/python/Cargo.toml version: 1.2.2, expected 1.2.3\n"
        "crates/marlin-ais/CHANGELOG.md: expected an empty [Unreleased] directly above "
        "`## [1.2.3] - yyyy-mm-dd`\n"
    )


def test_a_tag_that_is_v_and_the_version_passes(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _release_tree(monkeypatch, tmp_path)

    assert check_release.main(["--tag", "v1.2.3"]) == 0
    assert capsys.readouterr().out == (
        "release-check: every field and CHANGELOG agrees on 1.2.3, and the tag is v1.2.3\n"
    )


@pytest.mark.parametrize(
    "tag",
    [
        pytest.param("v1.2", id="shorter"),
        pytest.param("v1.2.4", id="another version"),
        pytest.param("1.2.3", id="without its v"),
        pytest.param("V1.2.3", id="capital V"),
        pytest.param("v1.2.3-rc.1", id="longer"),
        pytest.param("vendored", id="not a version"),
        pytest.param("", id="empty"),
    ],
)
def test_a_tag_that_is_not_v_and_the_version_is_reported(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    tag: str,
) -> None:
    _release_tree(monkeypatch, tmp_path)

    assert check_release.main(["--tag", tag]) == 1
    assert capsys.readouterr().err == f"tag: {tag}, expected v1.2.3\n"


def test_the_right_tag_on_a_tree_with_a_changelog_problem_exits_with_1(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(
        tmp_path / "bindings/python/CHANGELOG.md",
        "## [Unreleased]\n",
        "## [Unreleased]\n\n### Fixed\n\n- A wrong field.\n",
    )

    assert check_release.main(["--tag", "v1.2.3"]) == 1
    assert capsys.readouterr().err == (
        "bindings/python/CHANGELOG.md: expected an empty [Unreleased] directly above "
        "`## [1.2.3] - yyyy-mm-dd`\n"
    )


def test_a_tag_that_names_the_version_of_pyproject_alone_is_reported_with_the_field(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    # The workspace is the reference: a tag is held to it, and so is pyproject.toml.
    _release_tree(monkeypatch, tmp_path)
    _rewrite(
        tmp_path / "bindings/python/pyproject.toml", 'version = "1.2.3"', 'version = "1.2.2"'
    )

    assert check_release.main(["--tag", "v1.2.2"]) == 1
    assert capsys.readouterr().err == (
        "bindings/python/pyproject.toml version: 1.2.2, expected 1.2.3\n"
        "tag: v1.2.2, expected v1.2.3\n"
    )


def test_the_right_tag_on_a_tree_with_a_field_problem_exits_with_1(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _release_tree(monkeypatch, tmp_path)
    _rewrite(
        tmp_path / "bindings/python/pyproject.toml", 'version = "1.2.3"', 'version = "1.2.2"'
    )

    assert check_release.main(["--tag", "v1.2.3"]) == 1
    assert capsys.readouterr().err == (
        "bindings/python/pyproject.toml version: 1.2.2, expected 1.2.3\n"
    )


def test_without_a_tag_the_script_checks_none_and_reads_none_from_the_environment(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    _release_tree(monkeypatch, tmp_path)
    # What a run of the workflow has in its environment, here for another tag.
    monkeypatch.setenv("GITHUB_REF_NAME", "v9.9.9")

    assert check_release.main([]) == 0
    assert capsys.readouterr().out == (
        "release-check: every field and CHANGELOG agrees on 1.2.3\n"
    )


@pytest.mark.parametrize(
    "args",
    [
        pytest.param(["--tag"], id="tag without a name"),
        pytest.param(["--tag", "v1.2.3", "v1.2.3"], id="two names"),
        pytest.param(["v1.2.3"], id="name without --tag"),
        pytest.param(["--check", "v1.2.3"], id="another option"),
    ],
)
def test_arguments_the_script_does_not_know_print_the_usage_and_exit_with_2(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    args: list[str],
) -> None:
    # A tree with no problem, so that a script which ignored them exits with 0.
    _release_tree(monkeypatch, tmp_path)

    assert check_release.main(args) == 2
    assert capsys.readouterr().out == f"{check_release.__doc__}\n"


def test_the_publish_job_needs_the_release_check() -> None:
    publish = _job("publish")
    needs = [line for line in publish if line.startswith("    needs: ")]

    assert len(needs) == 1
    assert "release-check" in re.findall(r"[a-z-]+", needs[0].partition(": ")[2])
    # With no status function such as `always()` in it, the condition of
    # the job leaves it skipped when a job it needs has failed.
    assert [line for line in publish if line.startswith("    if: ")] == [
        "    if: startsWith(github.ref, 'refs/tags/v')"
    ]


def test_the_release_check_job_runs_the_script_with_the_tag() -> None:
    release_check = _job("release-check")

    assert "    if: startsWith(github.ref, 'refs/tags/v')" in release_check
    assert (
        '        run: python3 scripts/check_release.py --tag "$GITHUB_REF_NAME"' in release_check
    )


def test_the_script_finds_the_version_of_the_workspace_in_the_repository() -> None:
    assert check_release.workspace_version() == marlin.__version__


def test_the_fields_of_the_repository_carry_the_version_of_the_package() -> None:
    # Between two releases the CHANGELOGs hold entries under [Unreleased];
    # the fields move together in the prepare commit and agree on any commit.
    assert check_release.version_fields(marlin.__version__) == []


def test_the_script_reads_every_changelog_of_the_repository() -> None:
    crates = [
        path.relative_to(REPO_ROOT).as_posix()
        for path in REPO_ROOT.glob("crates/*/CHANGELOG.md")
    ]

    assert len(crates) > 0
    assert sorted(CHANGELOGS) == sorted([*crates, "bindings/python/CHANGELOG.md"])


def test_the_script_reads_every_pin_of_the_workspace_on_itself() -> None:
    manifest = (REPO_ROOT / "Cargo.toml").read_text(encoding="utf-8")
    pins = re.findall(r'^(marlin-[a-z0-9-]+) = \{[^}]*version = "', manifest, re.MULTILINE)

    # Against a version that no field carries, the script reports each one it reads.
    reported = [
        problem.partition(":")[0]
        for problem in check_release.version_fields("no such version")
        if "[workspace.dependencies]" in problem
    ]

    assert len(pins) > 0
    assert reported == [f"Cargo.toml [workspace.dependencies] {pin}" for pin in pins]
