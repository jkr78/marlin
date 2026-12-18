"""The links of the README, as the release build pins them for PyPI.

PyPI resolves no relative link, so `scripts/pin_readme_links.py` points
each one at the tag of the release before a wheel or an sdist is built.
"""

import importlib.util
import io
import re
import tarfile
import zipfile
from pathlib import Path

import pytest

import marlin

BINDINGS = Path(__file__).parent.parent.parent
REPO_ROOT = BINDINGS.parent.parent
SCRIPT = REPO_ROOT / "scripts" / "pin_readme_links.py"

if not SCRIPT.exists() and (REPO_ROOT / "PKG-INFO").exists():
    # An sdist carries these tests and not the scripts of the repository.
    # In a checkout the script is there, and its absence is an error.
    pytest.skip("needs the scripts of the repository", allow_module_level=True)

_spec = importlib.util.spec_from_file_location("pin_readme_links", SCRIPT)
assert _spec is not None and _spec.loader is not None
pin_readme_links = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(pin_readme_links)

REPOSITORY = "https://github.com/example/suite"


def _repository_tree(root: Path) -> Path:
    """A small checkout under `root`; returns the directory of its README."""
    readme_dir = root / "bindings" / "python"
    readme_dir.mkdir(parents=True)
    (readme_dir / "GUIDE.md").write_text("# Guide\n", encoding="utf-8")
    (root / "crates" / "marlin-ais").mkdir(parents=True)
    return readme_dir


def _script_reads(monkeypatch: pytest.MonkeyPatch, root: Path, readme: str) -> Path:
    """Point the script at a small checkout under `root`; returns its README."""
    readme_dir = _repository_tree(root)
    readme_path = readme_dir / "README.md"
    readme_path.write_text(readme, encoding="utf-8")
    pyproject = readme_dir / "pyproject.toml"
    pyproject.write_text(
        f'[project]\nversion = "1.2.3"\n\n[project.urls]\nRepository = "{REPOSITORY}"\n',
        encoding="utf-8",
    )
    monkeypatch.setattr(pin_readme_links, "ROOT", root)
    monkeypatch.setattr(pin_readme_links, "BINDINGS", readme_dir)
    monkeypatch.setattr(pin_readme_links, "README", readme_path)
    monkeypatch.setattr(pin_readme_links, "PYPROJECT", pyproject)
    return readme_path


def _wheel(dist_dir: Path, metadata: str) -> None:
    """A wheel in `dist_dir` whose metadata file reads `metadata`."""
    with zipfile.ZipFile(dist_dir / "pkg-1.2.3-py3-none-any.whl", "w") as wheel:
        wheel.writestr("pkg-1.2.3.dist-info/METADATA", metadata)


def _github_anchor(heading: str) -> str:
    """The anchor GitHub gives a heading that no other heading repeats."""
    kept = re.sub(r"[^\w\- ]", "", heading.strip().lower())
    return kept.replace(" ", "-")


def _headings(markdown: str) -> list[str]:
    """The headings of `markdown`; a `#` line of a code block is not one."""
    prose = re.sub(r"^```.*?^```", "", markdown, flags=re.MULTILINE | re.DOTALL)
    return re.findall(r"^#+ (.+)$", prose, re.MULTILINE)


def test_a_link_to_a_file_is_pinned_to_the_tag_as_a_blob(tmp_path: Path) -> None:
    readme_dir = _repository_tree(tmp_path)

    pinned = pin_readme_links.pin(
        "The [guide](GUIDE.md) has more.",
        readme_dir=readme_dir,
        root=tmp_path,
        repository=REPOSITORY,
        tag="v1.2.3",
    )

    assert pinned == (
        "The [guide](https://github.com/example/suite/blob/v1.2.3/"
        "bindings/python/GUIDE.md) has more."
    )


def test_a_pinned_link_keeps_its_fragment(tmp_path: Path) -> None:
    readme_dir = _repository_tree(tmp_path)

    pinned = pin_readme_links.pin(
        "[guide](GUIDE.md#ais-only)",
        readme_dir=readme_dir,
        root=tmp_path,
        repository=REPOSITORY,
        tag="v1.2.3",
    )

    assert pinned == (
        "[guide](https://github.com/example/suite/blob/v1.2.3/"
        "bindings/python/GUIDE.md#ais-only)"
    )


def test_a_pinned_link_keeps_its_title_and_the_space_before_its_target(
    tmp_path: Path,
) -> None:
    readme_dir = _repository_tree(tmp_path)

    pinned = pin_readme_links.pin(
        '[guide]( GUIDE.md "The guide")',
        readme_dir=readme_dir,
        root=tmp_path,
        repository=REPOSITORY,
        tag="v1.2.3",
    )

    assert pinned == (
        "[guide]( https://github.com/example/suite/blob/v1.2.3/"
        'bindings/python/GUIDE.md "The guide")'
    )


def test_a_link_to_a_directory_is_pinned_to_the_tag_as_a_tree(tmp_path: Path) -> None:
    readme_dir = _repository_tree(tmp_path)

    pinned = pin_readme_links.pin(
        "[`marlin-ais`](../../crates/marlin-ais),",
        readme_dir=readme_dir,
        root=tmp_path,
        repository=REPOSITORY,
        tag="v1.2.3",
    )

    assert pinned == (
        "[`marlin-ais`](https://github.com/example/suite/tree/v1.2.3/crates/marlin-ais),"
    )


def test_a_link_that_is_not_relative_is_left_as_written(tmp_path: Path) -> None:
    readme_dir = _repository_tree(tmp_path)
    text = (
        "[docs](https://docs.rs/marlin-klv/latest/marlin_klv/fn.decode.html#errors), "
        "[errors](#errors) and [mail](mailto:someone@example.com); "
        "`fields[0]` is not a link, and [host](//example.com/page) names a host.\n\n"
        '<a href="https://example.com/">absolute</a> ![badge](https://example.com/b.svg)\n\n'
        "[reference]: https://example.com/reference\n"
        "[in angle brackets]: <https://example.com/reference>\n"
        "[^1]: A footnote, which is no reference definition.\n"
    )

    pinned = pin_readme_links.pin(
        text, readme_dir=readme_dir, root=tmp_path, repository=REPOSITORY, tag="v1.2.3"
    )

    assert pinned == text


def test_a_link_to_a_path_that_does_not_exist_is_an_error(tmp_path: Path) -> None:
    readme_dir = _repository_tree(tmp_path)

    with pytest.raises(ValueError, match=r"`MISSING\.md#ais-only`: no such path"):
        pin_readme_links.pin(
            "[guide](MISSING.md#ais-only)",
            readme_dir=readme_dir,
            root=tmp_path,
            repository=REPOSITORY,
            tag="v1.2.3",
        )


def test_a_link_that_leaves_the_repository_is_an_error(tmp_path: Path) -> None:
    root = tmp_path / "checkout"
    readme_dir = _repository_tree(root)
    (tmp_path / "elsewhere.md").write_text("# Elsewhere\n", encoding="utf-8")

    with pytest.raises(
        ValueError, match=r"`\.\./\.\./\.\./elsewhere\.md`: outside the repository"
    ):
        pin_readme_links.pin(
            "[out](../../../elsewhere.md)",
            readme_dir=readme_dir,
            root=root,
            repository=REPOSITORY,
            tag="v1.2.3",
        )


@pytest.mark.parametrize(
    ("text", "where"),
    [
        pytest.param("![the guide](GUIDE.md)", "line 1: `GUIDE.md` is in an image", id="image"),
        pytest.param(
            "![the [long] guide]( GUIDE.md)",
            "line 1: `GUIDE.md` is in an image",
            id="image with brackets in its alt text",
        ),
        pytest.param(
            "See the [guide][g].\n\n   [g]: GUIDE.md\n",
            "line 3: `GUIDE.md` is in a reference definition",
            id="reference definition",
        ),
        pytest.param(
            '<a href="GUIDE.md">guide</a>',
            "line 1: `GUIDE.md` is in an HTML tag",
            id="href",
        ),
        pytest.param(
            "<A HREF='GUIDE.md'>guide</A>",
            "line 1: `GUIDE.md` is in an HTML tag",
            id="href in upper case and single quotes",
        ),
        pytest.param(
            "<a href=GUIDE.md>guide</a>",
            "line 1: `GUIDE.md` is in an HTML tag",
            id="href without quotes",
        ),
        pytest.param(
            '```python\nx = 1\n```\n\n<img alt="the guide" src="GUIDE.md">',
            "line 5: `GUIDE.md` is in an HTML tag",
            id="src after a code block",
        ),
    ],
)
def test_a_relative_address_that_is_not_in_an_inline_link_is_an_error(
    tmp_path: Path, text: str, where: str
) -> None:
    readme_dir = _repository_tree(tmp_path)

    with pytest.raises(
        ValueError, match=re.escape(f"{where}, and only an inline link is pinned")
    ):
        pin_readme_links.pin(
            text, readme_dir=readme_dir, root=tmp_path, repository=REPOSITORY, tag="v1.2.3"
        )


def test_code_is_not_read_as_a_reference_definition_or_an_html_tag(
    tmp_path: Path,
) -> None:
    readme_dir = _repository_tree(tmp_path)
    # The `<` of the payload opens no tag, though a `src =` follows it.
    text = (
        "```python\n"
        'parser.feed(b"!AIVDM,1,1,,A,13aEOK?P00PD2wVMdLDRhgvL289?,0*26")\n'
        'line = "!AIVDM,2,2,3,B,1@0000000000000,2*55 ww@2<0L,0*23"\n'
        'src = "capture.nmea"\n'
        "if a < b:\n"
        '    href = "capture.log"\n'
        "[INFO]: started\n"
        "```\n\n"
        'A width of `{mmsi:<10}` pads, and `src = "capture.nmea"` names a file.\n'
    )

    pinned = pin_readme_links.pin(
        text, readme_dir=readme_dir, root=tmp_path, repository=REPOSITORY, tag="v1.2.3"
    )

    assert pinned == text
    assert pin_readme_links.relative_links(text) == []


def test_relative_links_lists_the_addresses_that_pypi_cannot_resolve() -> None:
    text = (
        "[guide](GUIDE.md#ais-only), [crate]( ../../crates/marlin-ais), "
        "[docs](https://docs.rs/marlin-klv), [errors](#errors), ![logo](logo.png)\n\n"
        '<a href="CHANGELOG.md">changes</a> <a href="https://example.com/">absolute</a>\n\n'
        "[reference]: docs/reference.md\n"
        "[absolute]: https://example.com/reference\n"
    )

    assert pin_readme_links.relative_links(text) == [
        "GUIDE.md#ais-only",
        "../../crates/marlin-ais",
        "logo.png",
        "docs/reference.md",
        "CHANGELOG.md",
    ]


def test_the_readme_is_pinned_to_the_tag_of_the_version() -> None:
    readme = (BINDINGS / "README.md").read_text(encoding="utf-8")
    relative = pin_readme_links.relative_links(readme)
    # The README of the repository is the one with relative links: a
    # pinned one is never committed.
    assert relative != []

    pinned = pin_readme_links.pin_readme(readme)

    assert pin_readme_links.relative_links(pinned) == []
    repository = pin_readme_links.pyproject_value("Repository")
    on_the_tag = re.compile(
        rf"\]\({re.escape(repository)}/(?:blob|tree)/v{re.escape(marlin.__version__)}/"
    )
    assert len(on_the_tag.findall(pinned)) == len(relative)


def test_a_fragment_of_a_readme_link_names_a_heading_of_its_target() -> None:
    readme = (BINDINGS / "README.md").read_text(encoding="utf-8")
    to_a_heading = [
        target for target in pin_readme_links.relative_links(readme) if ".md#" in target
    ]
    # With no such link in the README this test holds nothing, and it goes.
    assert to_a_heading != []

    for target in to_a_heading:
        path, _, fragment = target.partition("#")
        linked = (BINDINGS / path).read_text(encoding="utf-8")
        anchors = {_github_anchor(heading) for heading in _headings(linked)}
        assert fragment in anchors, f"{target}: no such heading in {path}"


def test_check_reports_a_relative_link_in_the_metadata_of_a_wheel(
    tmp_path: Path,
) -> None:
    _wheel(tmp_path, "Name: pkg\nVersion: 1.2.3\n\nSee the [guide](GUIDE.md#ais-only).\n")

    assert pin_readme_links.check(tmp_path) == [
        "pkg-1.2.3-py3-none-any.whl: relative link `GUIDE.md#ais-only`"
    ]


def test_check_reports_a_relative_link_in_the_metadata_of_an_sdist(
    tmp_path: Path,
) -> None:
    pkg_info = b"Name: pkg\nVersion: 1.2.3\n\n[crate](../../crates/marlin-ais)\n"
    with tarfile.open(tmp_path / "pkg-1.2.3.tar.gz", "w:gz") as sdist:
        member = tarfile.TarInfo("pkg-1.2.3/PKG-INFO")
        member.size = len(pkg_info)
        sdist.addfile(member, io.BytesIO(pkg_info))

    assert pin_readme_links.check(tmp_path) == [
        "pkg-1.2.3.tar.gz: relative link `../../crates/marlin-ais`"
    ]


def test_check_passes_metadata_whose_links_are_all_absolute(tmp_path: Path) -> None:
    _wheel(
        tmp_path,
        "Name: pkg\nVersion: 1.2.3\n\n"
        "[guide](https://github.com/example/suite/blob/v1.2.3/GUIDE.md) "
        "and [errors](#errors).\n",
    )

    assert pin_readme_links.check(tmp_path) == []


def test_check_reads_the_metadata_of_the_wheel_and_not_of_a_package_inside(
    tmp_path: Path,
) -> None:
    with zipfile.ZipFile(tmp_path / "pkg-1.2.3-py3-none-any.whl", "w") as wheel:
        wheel.writestr(
            "pkg/vendored/other-9.9.dist-info/METADATA", "Name: other\n\nNo link.\n"
        )
        wheel.writestr(
            "pkg-1.2.3.dist-info/METADATA", "Name: pkg\n\n[guide](GUIDE.md)\n"
        )

    assert pin_readme_links.check(tmp_path) == [
        "pkg-1.2.3-py3-none-any.whl: relative link `GUIDE.md`"
    ]


def test_check_reads_the_metadata_of_the_sdist_and_not_of_a_package_inside(
    tmp_path: Path,
) -> None:
    with tarfile.open(tmp_path / "pkg-1.2.3.tar.gz", "w:gz") as sdist:
        for name, text in [
            ("pkg-1.2.3/vendored/other-9.9/PKG-INFO", b"Name: other\n\nNo link.\n"),
            ("pkg-1.2.3/PKG-INFO", b"Name: pkg\n\n[guide](GUIDE.md)\n"),
        ]:
            member = tarfile.TarInfo(name)
            member.size = len(text)
            sdist.addfile(member, io.BytesIO(text))

    assert pin_readme_links.check(tmp_path) == [
        "pkg-1.2.3.tar.gz: relative link `GUIDE.md`"
    ]


def test_check_reports_a_directory_with_nothing_to_check(tmp_path: Path) -> None:
    assert pin_readme_links.check(tmp_path) == [f"{tmp_path}: no wheel and no sdist"]


def test_check_reports_a_wheel_without_metadata(tmp_path: Path) -> None:
    with zipfile.ZipFile(tmp_path / "pkg-1.2.3-py3-none-any.whl", "w") as wheel:
        wheel.writestr("pkg/__init__.py", "")

    assert pin_readme_links.check(tmp_path) == [
        "pkg-1.2.3-py3-none-any.whl: no metadata file"
    ]


def test_the_check_exits_with_1_for_a_relative_link(tmp_path: Path) -> None:
    _wheel(tmp_path, "Name: pkg\n\n[guide](GUIDE.md)\n")

    assert pin_readme_links.main(["--check", str(tmp_path)]) == 1


def test_the_check_exits_with_0_when_every_link_is_absolute(tmp_path: Path) -> None:
    _wheel(tmp_path, "Name: pkg\n\n[guide](https://example.com/GUIDE.md)\n")

    assert pin_readme_links.main(["--check", str(tmp_path)]) == 0


def test_an_argument_the_script_does_not_know_exits_with_2(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # A README of its own, as below: a script that took the argument for
    # none would rewrite the one it reads.
    readme = _script_reads(monkeypatch, tmp_path, "The [guide](GUIDE.md) has more.\n")

    assert pin_readme_links.main(["--pin"]) == 2
    assert readme.read_text(encoding="utf-8") == "The [guide](GUIDE.md) has more.\n"


def test_the_check_without_a_directory_exits_with_2(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    readme = _script_reads(monkeypatch, tmp_path, "The [guide](GUIDE.md) has more.\n")

    assert pin_readme_links.main(["--check"]) == 2
    assert readme.read_text(encoding="utf-8") == "The [guide](GUIDE.md) has more.\n"


def test_the_script_rewrites_the_readme_in_place_and_exits_with_0(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    readme = _script_reads(monkeypatch, tmp_path, "The [guide](GUIDE.md) has more.\n")

    assert pin_readme_links.main([]) == 0
    assert readme.read_text(encoding="utf-8") == (
        "The [guide](https://github.com/example/suite/blob/v1.2.3/"
        "bindings/python/GUIDE.md) has more.\n"
    )


def test_the_script_exits_with_1_and_leaves_the_readme_for_a_link_it_cannot_pin(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    readme = _script_reads(monkeypatch, tmp_path, "The [guide](MISSING.md) has more.\n")

    assert pin_readme_links.main([]) == 1
    assert readme.read_text(encoding="utf-8") == "The [guide](MISSING.md) has more.\n"
