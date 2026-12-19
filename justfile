# Marlin — common task runner.
#
# Run `just` with no args to list recipes. Most recipes are thin wrappers
# around cargo so that normal `cargo`-level commands still work; this is
# just a cheat sheet with the right args pre-filled.
#
# Needs just 1.27.0 or newer, for the `[doc]` attribute. The list shows
# the last line of the comment above a recipe, so a recipe whose comment
# runs past one line carries a `[doc("...")]` with its one-line summary.

# Default fuzz duration in seconds. Override on the CLI: `just fuzz 300`.
fuzz_time := "60"

# List available recipes.
default:
    @just --list

# ---------------------------------------------------------------------------
# Build / test / lint
# ---------------------------------------------------------------------------

# Build the whole workspace (all targets).
build:
    cargo build --workspace --all-targets

# Run the test suite with the default features (unit + integration +
# doctests).
[doc("Run the tests with the default features.")]
test:
    cargo test --workspace --all-targets
    cargo test --workspace --doc

# Run the envelope tests with the `tracing` feature on. A quick local
# check; `test-all-features` is the gate.
[doc("Run the envelope tests with the `tracing` feature on.")]
test-tracing:
    cargo test -p marlin-nmea-envelope --features tracing

# Run the tests with every cargo feature on (`tracing` in the envelope,
# `bytes` in marlin-klv). `test` builds with the default features, so the
# code and the tests behind a feature are compiled and run only here.
[doc("Run the tests with every cargo feature on.")]
test-all-features:
    cargo test --workspace --all-targets --all-features
    cargo test --workspace --doc --all-features

# Run clippy across all targets with warnings promoted to errors, with
# the default features and then with every feature: an unused item shows
# only without the feature that uses it, and feature-gated code is linted
# only with it. This is the same gate the CI uses.
[doc("Run clippy with the default features, then with every feature.")]
lint:
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy --workspace --all-targets --all-features -- -D warnings

# Check formatting without modifying files.
fmt-check:
    cargo fmt --all --check

# Format in place, the bindings crate included.
fmt: py-fmt
    cargo fmt --all

# Build rustdoc with warnings promoted to errors, with every feature on,
# as docs.rs builds it: an item behind a feature is documented only then.
# Matches CI.
[doc("Build rustdoc with every feature on and warnings as errors.")]
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features

# Open the rendered docs in the browser (local dev convenience).
doc-open:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --open

# Run what the check job of the CI workflow runs, in order, with the
# toolchain and commit checks around it. Use before pushing. Includes the
# workspace-excluded fuzz crate's fmt + clippy (stable — see below). That
# workflow has three more jobs, which are not run here. Two need other
# toolchains: `just msrv` (Rust 1.82) and the nightly fuzz smoke (`just
# fuzz envelope 30`). The third verifies the lockfile of the actions:
# `gh actions-lock --verify`. The Python bindings have a workflow of
# their own; `just py-ci` is its local gate, and `just py-msrv` (Rust
# 1.85) is its MSRV job. Of the `py-*` recipes one runs here,
# `py-lock-check`: a change to a crate can make their lockfile stale.
[doc("Run what the CI check job runs, with the toolchain and commit checks.")]
ci: toolchain-check fmt-check build test test-all-features lint doc fuzz-fmt-check fuzz-lint py-lock-check todo-check doc-width-check spell-check commit-check

# Build with the minimum supported Rust version, as CI's msrv job does:
# with the default features, then with every feature. The version is
# `rust-version` in the workspace Cargo.toml. Needs the toolchain:
# `rustup toolchain install 1.82`.
[doc("Build with the minimum supported Rust version, as CI's msrv job does.")]
msrv:
    RUSTFLAGS="-D warnings" cargo +1.82 build --workspace --all-targets
    RUSTFLAGS="-D warnings" cargo +1.82 build --workspace --all-targets --all-features

# CI builds with the newest stable rustc, so a local stable that is behind
# it can pass here and go red there (a new clippy lint for 0.2.0, a changed
# std error message for 0.3.0). Fails when rustup reports a stable update.
[doc("Fail when the local stable rustc is behind the newest stable.")]
toolchain-check:
    #!/usr/bin/env bash
    set -euo pipefail
    # `rustup check` can exit non-zero after printing its report (a failed
    # self-update probe), so the report is captured before it is read.
    report=$(rustup check || true)
    if grep -E '^stable-.*update available' <<<"$report"; then
        echo "local stable rustc is behind the one CI runs: rustup update stable" >&2
        exit 1
    fi

# Check the mechanical TODO.md card rules (title length, DONE format).
todo-check:
    python3 scripts/check_todo.py TODO.md

# Rustdoc comment lines within the crate's prose width; rustfmt leaves
# comments alone.
[doc("Check that rustdoc comment lines fit the crate's prose width.")]
doc-width-check:
    python3 scripts/check_doc_width.py

# The spell checker and the one version of it that CI installs. A newer
# one brings a newer dictionary, so the version moves in a commit of its
# own.
typos_version := "1.53.0"

# The paths that are written in American English, as NMEA 0183 and MISB
# ST 0601 are (ADR-0020). Everything else is British.
spell_american := "crates/marlin-nmea-envelope crates/marlin-nmea-0183 crates/marlin-klv bindings/python/src/envelope.rs bindings/python/src/nmea.rs bindings/python/src/klv.rs bindings/python/python/marlin/envelope bindings/python/python/marlin/nmea bindings/python/python/marlin/klv"

# Spelling, one run for each dialect: British over everything but the
# American paths, then American over those. `typos.toml` holds what both
# runs exempt. British does not flag "meters", which is also a British
# word. Needs typos-cli at `typos_version`; a run without it prints the
# install command.
[doc("Check spelling: American in the NMEA and KLV paths, British elsewhere.")]
spell-check:
    #!/usr/bin/env bash
    set -euo pipefail
    found=$(typos --version 2>/dev/null || true)
    if [[ "$found" != "typos-cli {{typos_version}}" ]]; then
        echo "spell-check needs typos-cli {{typos_version}}, found '${found:-none}': cargo install typos-cli --version {{typos_version}} --locked" >&2
        exit 1
    fi
    american=({{spell_american}})
    status=0
    typos "${american[@]/#/--exclude=}" || status=$?
    typos --locale en-us "${american[@]}" || status=$?
    exit "$status"

# Commit subjects on this branch: `[scope] lowercase subject`. Skipped when
# `main` is not a local ref.
[doc("Check the commit subjects on this branch: `[scope] lowercase subject`.")]
commit-check:
    python3 scripts/check_commits.py main..HEAD

# ---------------------------------------------------------------------------
# Fuzzing (requires nightly + cargo-fuzz)
# ---------------------------------------------------------------------------

# Build all fuzz targets. Catches compile errors without actually
# fuzzing. Useful after API changes.
[doc("Build all fuzz targets without fuzzing.")]
fuzz-build:
    cd fuzz && cargo +nightly fuzz build

# Check formatting of the fuzz crate. It's workspace-excluded, so
# `just fmt-check` never sees it. Runs on stable — fmt needs no nightly.
[doc("Check formatting of the fuzz crate.")]
fuzz-fmt-check:
    cd fuzz && cargo fmt --check

# Clippy the fuzz targets with warnings as errors. Workspace-excluded,
# so `just lint` skips them. Runs on stable: cargo-fuzz's nightly is only
# needed to *run* the fuzzer (sanitizers), not to check/lint the harnesses.
[doc("Run clippy on the fuzz targets with warnings as errors.")]
fuzz-lint:
    cd fuzz && cargo clippy --all-targets -- -D warnings

# Bootstrap the libfuzzer working corpus from the persistent regression
# seeds at fuzz/seeds/<target>/. Idempotent: cp -n preserves any better
# minimisations libfuzzer may have produced since the seed was curated.
# Auto-invoked by `just fuzz`.
[doc("Copy the regression seeds into the working corpus of `target`.")]
fuzz-bootstrap target="envelope":
    @mkdir -p fuzz/corpus/{{target}}
    @cp -n fuzz/seeds/{{target}}/* fuzz/corpus/{{target}}/ 2>/dev/null || :

# Run a single fuzz target. `target` is one of `envelope`, `ais_armor`,
# `ais_bit_reader`, `ais_parser`, `ais_reassembler`, `ais_tagged_parser`,
# `tag_block_groups`, `nmea_0183_decode`, `klv_decode`, `klv_encode`,
# `klv_packets`. Duration is in seconds (default 60).
# Bootstraps the corpus from fuzz/seeds/ first so the regression suite
# is always part of the working set.
# Usage: `just fuzz envelope 300`, `just fuzz ais_parser`.
[doc("Run one fuzz target for `duration` seconds.")]
fuzz target="envelope" duration=fuzz_time: (fuzz-bootstrap target)
    cd fuzz && cargo +nightly fuzz run {{target}} -- -max_total_time={{duration}} -print_final_stats=1

# Smoke-test every target for 30 s each. CI runs one of them,
# `envelope`, on a push to `main` and on a pull request.
[doc("Smoke-test every fuzz target for 30 s each.")]
fuzz-smoke-all:
    @just fuzz envelope 30
    @just fuzz ais_armor 30
    @just fuzz ais_bit_reader 30
    @just fuzz ais_parser 30
    @just fuzz ais_reassembler 30
    @just fuzz ais_tagged_parser 30
    @just fuzz tag_block_groups 30
    @just fuzz nmea_0183_decode 30
    @just fuzz klv_decode 30
    @just fuzz klv_encode 30
    @just fuzz klv_packets 30

# Long-form fuzz run (one CPU-hour per target) — required before a
# release.
[doc("Fuzz every target for one CPU-hour each, as a release requires.")]
fuzz-release:
    @just fuzz envelope 3600
    @just fuzz ais_armor 3600
    @just fuzz ais_bit_reader 3600
    @just fuzz ais_parser 3600
    @just fuzz ais_reassembler 3600
    @just fuzz ais_tagged_parser 3600
    @just fuzz tag_block_groups 3600
    @just fuzz nmea_0183_decode 3600
    @just fuzz klv_decode 3600
    @just fuzz klv_encode 3600
    @just fuzz klv_packets 3600

# List the current fuzz corpus size (number of inputs libfuzzer has kept)
# for the given target.
[doc("Count the inputs in the working corpus of `target`.")]
fuzz-corpus-size target="envelope":
    @ls fuzz/corpus/{{target}} 2>/dev/null | wc -l

# Delete every fuzz corpus and any crash artifacts. Use when starting
# fresh after large parser changes would invalidate accumulated coverage.
[doc("Delete every working corpus and any crash artifacts.")]
fuzz-clean:
    rm -rf fuzz/corpus fuzz/artifacts

# ---------------------------------------------------------------------------
# Release helpers
# ---------------------------------------------------------------------------

# Produce a release build. Uses the `lto = "thin"` profile from Cargo.toml.
release:
    cargo build --workspace --release

# Gate for the `release: prepare vX.Y.Z` commit: every version field agrees
# with the workspace version and every CHANGELOG carries a dated section for
# it with nothing left under [Unreleased]. Then cargo-semver-checks compares
# the public API of each crate with its latest version on crates.io: a
# release whose version says it is not breaking fails when it holds a break
# the tool can see. It does not see every break, so a pass is a floor. For a
# breaking release the tool runs no check; read `just semver-report` for
# that one. The full order, and what the tool misses, is docs/release.md.
[doc("Gate the release prepare commit: versions, changelogs, semver.")]
release-check: semver-tool-check
    python3 scripts/check_release.py
    cargo semver-checks --workspace

# Every break that cargo-semver-checks can see between the latest version on
# crates.io and this tree, whatever the version here says. Each one needs an
# entry under "Changed (BREAKING)" in a changelog. A report and no gate: it
# fails when it lists a break. The tool does not see every break, so an
# empty report does not say that nothing breaks; docs/release.md names what
# it misses.
[doc("List every break cargo-semver-checks sees against crates.io.")]
semver-report: semver-tool-check
    cargo semver-checks --workspace --release-type minor

# Fails when cargo-semver-checks is not installed. The tool reads rustdoc
# JSON, whose format follows the stable rustc, so no version of it is
# pinned: after a new stable it may need installing again.
[private]
semver-tool-check:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! cargo semver-checks --version >/dev/null 2>&1; then
        echo "needs cargo-semver-checks: cargo install cargo-semver-checks --locked" >&2
        exit 1
    fi

# --- Python bindings ---
#
# Every recipe runs its tools from one virtualenv, so nothing has to be
# activated or on PATH. Default: `.venv` at the repo root, the one CI and
# `bindings/python/pyrightconfig.json` use. `just py-setup` creates and fills
# it. Another interpreter: `just py_venv=/abs/path/to/venv py-ci`.
py_venv := justfile_directory() / ".venv"
py := py_venv / "bin/python"

# The dev tools are the `dev` extra: maturin, pytest, hypothesis, mypy, pyright.
# Create the Python virtualenv if missing and install the dev tools into it.
[doc("Create the Python virtualenv if missing and install the dev tools.")]
py-setup:
    test -x {{py}} || python3 -m venv {{py_venv}}
    {{py}} -m pip install --quiet --upgrade pip
    {{py}} -m pip install --quiet -e 'bindings/python[dev]'

# Build the extension and install it into the virtualenv.
py-dev:
    cd bindings/python && VIRTUAL_ENV={{py_venv}} {{py}} -m maturin develop --release

# Build a release wheel of the Python bindings.
py-build:
    cd bindings/python && {{py}} -m maturin build --release

# Run the Python tests against a fresh build of the extension.
py-test: py-dev
    cd bindings/python && {{py}} -m pytest tests/ -v

# stubtest compares the public stubs with the built extension, which
# `py-dev` builds first. Needs mypy >= 1.19, which the dev extra and CI
# require (verified with 2.4.0 on Python 3.10 and 3.14). Findings that are
# not stub bugs live in bindings/python/stubtest-allowlist.txt.
[doc("Run mypy, pyright and stubtest over the Python bindings.")]
py-type-check: py-dev
    cd bindings/python && {{py}} -m mypy --strict .
    cd bindings/python && {{py}} -m pyright
    cd bindings/python && {{py}} -m mypy.stubtest marlin --ignore-missing-stub --allowlist stubtest-allowlist.txt

# Format the bindings crate Rust in place; `just fmt` calls this.
py-fmt:
    cd bindings/python && cargo fmt

# Check formatting of the bindings crate Rust. The crate is workspace-
# excluded, so `just fmt-check` never sees it.
[doc("Check formatting of the bindings crate Rust.")]
py-fmt-check:
    cd bindings/python && cargo fmt --check

# Clippy the bindings crate Rust with warnings as errors. Workspace-
# excluded, so `just lint` skips it. `--locked`: cargo writes a lockfile
# that does not match again and carries on, and maturin refuses one, so
# this stops where maturin would.
[doc("Run clippy on the bindings crate Rust with warnings as errors.")]
py-lint:
    cd bindings/python && cargo clippy --locked --all-targets -- -D warnings

# Check that the lockfile of the bindings matches their manifest and the
# crates that they take by path. A new version or a new dependency of a
# crate makes it stale, and every build that maturin or a recipe makes
# then stops; `cargo update -w` in bindings/python writes it again. The
# one `py-*` recipe that is part of `ci`. Needs no Python.
[doc("Check that the lockfile of the bindings matches the crates.")]
py-lock-check:
    cd bindings/python && cargo metadata --locked --format-version 1 > /dev/null

# Build the bindings crate with its minimum Rust version, as the msrv job
# of the bindings workflow does. The version is `rust-version` in
# bindings/python/Cargo.toml. The bindings are not part of the workspace,
# so `just msrv` does not build them. It builds the versions of their
# lockfile, which are the ones that the sdist carries. Not part of
# `py-ci`: it needs a second toolchain, `rustup toolchain install 1.85`.
[doc("Build the bindings crate with its minimum Rust version.")]
py-msrv:
    cd bindings/python && RUSTFLAGS="-D warnings" cargo +1.85 build --locked --all-targets

# Regenerate the golden files of the Python tests.
py-golden-regenerate: py-dev
    cd bindings/python && MARLIN_REGENERATE_GOLDENS=1 {{py}} -m pytest tests/golden -v

# Everything the Python bindings CI job checks. Run `just py-setup` once first.
py-ci: py-fmt-check py-lint py-dev py-test py-type-check

# The CI matrix: `py-ci` on the oldest and the newest Python that the
# classifiers of the package name, each in its own venv under
# .venv-<version>, created on first run. Release-day step; doubles the
# gate's time, so not part of `py-ci`.
py_matrix := "3.10 3.15"

# Run `py-ci` on each Python version of the CI matrix.
py-ci-all:
    #!/usr/bin/env bash
    set -euo pipefail
    for v in {{py_matrix}}; do
        venv="{{justfile_directory()}}/.venv-$v"
        test -x "$venv/bin/python" || "python$v" -m venv "$venv"
        just py_venv="$venv" py-setup py-ci
    done
