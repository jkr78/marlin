#!/usr/bin/env python3
"""Point the relative links of the bindings README at the tag of the release.

PyPI shows `bindings/python/README.md` as the page of marlin-py and resolves
no relative link. The README keeps its relative links, which GitHub resolves
on every branch and tag, and the build of a wheel or an sdist runs this
script first. Rules:
- a relative link to a file becomes `<repository>/blob/vX.Y.Z/<path>`, and
  one to a directory `<repository>/tree/vX.Y.Z/<path>`; the fragment stays
- an absolute link and a `#fragment` link stay as written
- a link to a path that does not exist, or that leaves the repository, is
  an error
- only an inline link, `[text](target)`, is pinned, one inside a code block
  too; outside a fenced code block, a relative address in an image, in a
  reference definition or in an `href` or `src` of an HTML tag is an error

The repository and the version are those of `bindings/python/pyproject.toml`.

Usage: scripts/pin_readme_links.py              rewrite the README in place
       scripts/pin_readme_links.py --check DIR  fail when the metadata of a
                                                wheel or an sdist in DIR has
                                                a relative link
"""

import re
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BINDINGS = ROOT / "bindings" / "python"
README = BINDINGS / "README.md"
PYPROJECT = BINDINGS / "pyproject.toml"

# The target of an inline link. Spaces may come before it, and it ends at
# the `)` or at the space before a title.
LINK = re.compile(r"(?P<open>\]\(\s*)(?P<target>[^)\s]+)")
# Three forms that carry an address and that `pin` does not rewrite. An
# image is an inline link with a `!` before it: it needs the address of the
# file and not of its page. Its alt text may hold one pair of brackets.
IMAGE = re.compile(r"!\[(?:[^\[\]]|\[[^\]]*\])*\]\(\s*(?P<target>[^)\s]+)")
# The other two, each under the name an error gives it. A definition whose
# label starts with `^` is a footnote. A tag starts with a letter, so that
# a `<` of a payload or of a comparison opens none.
NOT_INLINE = {
    "a reference definition": re.compile(
        r"^ {0,3}\[(?!\^)[^\]]+\]:\s*<?(?P<target>[^\s>]+)", re.MULTILINE
    ),
    "an HTML tag": re.compile(
        r"""<[A-Za-z][^<>]*\b(?:href|src)\s*=\s*["']?(?P<target>[^"'\s>]+)""",
        re.IGNORECASE,
    ),
}
# A fenced code block, which holds code and none of the three forms.
FENCE = re.compile(r"^```.*?^```", re.MULTILINE | re.DOTALL)
# A scheme (`https:`, `mailto:`), a protocol-relative `//host`, or a fragment.
NOT_RELATIVE = re.compile(r"[A-Za-z][A-Za-z0-9+.-]*:|//|#")


def is_relative(target: str) -> bool:
    """True for an address that a page resolves against its own."""
    return NOT_RELATIVE.match(target) is None


def relative_in(
    forms: dict[str, re.Pattern[str]], text: str
) -> list[tuple[int, str, str]]:
    """The relative addresses that `text` has in `forms`, outside a code block.

    Each comes as its line, the name of its form and the address, by form.
    """
    # A line break for each one of a block, so the line numbers stay.
    prose = FENCE.sub(lambda block: "\n" * block.group(0).count("\n"), text)
    return [
        (prose.count("\n", 0, found.start()) + 1, name, found.group("target"))
        for name, form in forms.items()
        for found in form.finditer(prose)
        if is_relative(found.group("target"))
    ]


def relative_links(text: str) -> list[str]:
    """Every relative address of `text`, which PyPI would not resolve.

    Those of the inline links and the images come first, then those of the
    reference definitions, then those of the HTML tags.
    """
    inline = [found.group("target") for found in LINK.finditer(text)]
    return [
        *(target for target in inline if is_relative(target)),
        *(target for _, _, target in relative_in(NOT_INLINE, text)),
    ]


def pin(text: str, *, readme_dir: Path, root: Path, repository: str, tag: str) -> str:
    """`text` with each relative link pointed at `tag` of `repository`.

    A link is relative to `readme_dir`, and `root` is the checkout of
    `repository`. Raises `ValueError` for a target that is not a path
    under `root`, and for a relative address in a form that is not pinned.
    """
    not_pinned = relative_in({"an image": IMAGE, **NOT_INLINE}, text)
    if not_pinned:
        line, form, target = not_pinned[0]
        raise ValueError(
            f"line {line}: `{target}` is in {form}, and only an inline link is pinned"
        )
    root = root.resolve()

    def pinned(link: re.Match[str]) -> str:
        target = link.group("target")
        if not is_relative(target):
            return link.group(0)
        path, hash_sign, fragment = target.partition("#")
        resolved = (readme_dir / path).resolve()
        if not resolved.is_relative_to(root):
            raise ValueError(f"`{target}`: outside the repository")
        if not resolved.exists():
            raise ValueError(f"`{target}`: no such path")
        kind = "tree" if resolved.is_dir() else "blob"
        in_repository = resolved.relative_to(root).as_posix()
        url = f"{repository}/{kind}/{tag}/{in_repository}{hash_sign}{fragment}"
        return link.group("open") + url

    return LINK.sub(pinned, text)


def pyproject_value(key: str) -> str:
    """The string that `key` has in the pyproject.toml of the bindings."""
    found = re.search(
        rf'^{key} = "([^"]+)"$', PYPROJECT.read_text(encoding="utf-8"), re.MULTILINE
    )
    if found is None:
        raise ValueError(f"{PYPROJECT}: no `{key}`")
    return found.group(1)


def pin_readme(text: str) -> str:
    """`text`, the README of the bindings, with its links on the release tag."""
    return pin(
        text,
        readme_dir=BINDINGS,
        root=ROOT,
        repository=pyproject_value("Repository"),
        tag="v" + pyproject_value("version"),
    )


def metadata(path: Path) -> str | None:
    """The metadata file of a wheel or an sdist, or None when it has none."""
    # The one at the top in either: a package inside may carry its own.
    if path.suffix == ".whl":
        with zipfile.ZipFile(path) as wheel:
            for name in wheel.namelist():
                if name.count("/") == 1 and name.endswith(".dist-info/METADATA"):
                    return wheel.read(name).decode("utf-8")
        return None
    with tarfile.open(path) as sdist:
        for member in sdist.getmembers():
            if member.name.count("/") == 1 and member.name.endswith("/PKG-INFO"):
                packed = sdist.extractfile(member)
                return packed.read().decode("utf-8") if packed else None
    return None


def check(dist_dir: Path) -> list[str]:
    """Problems with the wheels and the sdists in `dist_dir`.

    A relative link in the metadata of one, a file without metadata, and a
    directory that holds neither a wheel nor an sdist.
    """
    files = sorted([*dist_dir.glob("*.whl"), *dist_dir.glob("*.tar.gz")])
    if not files:
        return [f"{dist_dir}: no wheel and no sdist"]
    problems = []
    for path in files:
        text = metadata(path)
        if text is None:
            problems.append(f"{path.name}: no metadata file")
            continue
        problems += [
            f"{path.name}: relative link `{target}`" for target in relative_links(text)
        ]
    return problems


def main(args: list[str]) -> int:
    if len(args) == 2 and args[0] == "--check":
        problems = check(Path(args[1]))
        for problem in problems:
            print(problem)
        return 1 if problems else 0
    if args:
        print(__doc__)
        return 2
    # Bytes in and out, so the line ends of a Windows checkout stay.
    before = README.read_bytes().decode("utf-8")
    try:
        after = pin_readme(before)
    except ValueError as error:
        print(f"{README}: {error}")
        return 1
    README.write_bytes(after.encode("utf-8"))
    print(f"{README}: {len(relative_links(before))} relative links pinned")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
