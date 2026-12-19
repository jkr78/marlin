# Releasing

The suite releases in lockstep: the five crates and marlin-py move to one
version in one `release: prepare vX.Y.Z` commit. The order below is the
part that matters; each step's command is in the justfile.

1. **Fuzz.** `just fuzz-release` runs every target for one CPU-hour each.
   Zero artifacts is the bar; record the executions on the TODO card that
   asked for the run, if one did.
2. **Prepare.** Bump `[workspace.package] version` and the two pins under
   `[workspace.dependencies]` in `Cargo.toml`; the bindings crate's
   `Cargo.toml`, `pyproject.toml` and the version test; move every
   CHANGELOG's `[Unreleased]` content under `## [X.Y.Z] - yyyy-mm-dd`,
   leaving `[Unreleased]` empty, with a "lockstep bump, no behavioural
   change" entry for a crate without changes. `cargo update -w` refreshes
   the lockfile of the workspace. `cargo update` in `bindings/python`
   refreshes the one of the bindings, which holds the versions of the
   crates and decides what the wheels and the sdist are built from: it
   takes, of each dependency, the newest version that `Cargo.toml`
   allows and that builds with the Rust version of the bindings, and the
   gate of step 3 tests that set; the MSRV job of the bindings builds it
   with their minimum Rust version in step 4. `just
   release-check` confirms the fields agree and has `cargo-semver-checks`
   compare the public API of each crate with
   its latest version on crates.io. A release whose version says it is
   not breaking fails there when it holds a break the tool can see. For
   a breaking release the tool runs no check: read `just semver-report`
   instead, which lists every such break since that version, and find
   each one under "Changed (BREAKING)" in a changelog. The tool sees a
   type, function, method, constant, field or variant that was removed
   or renamed, a `#[non_exhaustive]` that was added, a field or a
   variant added to a type that is not marked, and a changed
   discriminant. It does not see every break: not a changed type, such
   as that of a field or a parameter, not a removed trait impl that
   was written by hand, and no change of behaviour. So a pass or an
   empty report does not say that the release breaks nothing. Install
   it with `cargo install cargo-semver-checks --locked`, and again when
   a new stable rustc is ahead of it.
3. **Gate.** `just ci` and `just py-ci-all` green: the Rust gate starts by
   confirming the local stable rustc is the one CI runs, and the Python
   gate runs on the oldest and the newest Python that the classifiers
   of the package name, as the CI matrix does.
4. **Push main and wait for green.** Both workflows must pass on the
   commit before it is tagged: the tag's own workflow publishes marlin-py
   and needs the test jobs green.
5. **Tag that commit.** `git tag -a vX.Y.Z` on the green commit, then
   `python3 scripts/check_release.py --tag vX.Y.Z` in that checkout, then
   `git push origin vX.Y.Z`. The Python bindings workflow builds the
   wheels and publishes to PyPI through trusted publishing; watch it with
   `gh run watch`. The run of the tag makes the same check, which no run
   on `main` makes, so green in step 4 does not include it. It publishes
   nothing unless the script passes on the tagged tree and the tag is
   `v` and the version. A run that fails there has uploaded nothing:
   delete the tag (`git push origin :refs/tags/<tag>`, then
   `git tag -d <tag>`), and tag again under the right name, or on a
   commit that passes the script when it is the tree that failed. A job
   that stops at "Set up job" over the lockfile of the actions has
   uploaded nothing either. Delete the tag in the same way.
   `gh actions-lock --verify` on `main` says which entry is wrong, and
   the head of `.github/workflows/ci.yml` says how the lockfile is
   written again. The tag goes on the commit that fixes it, once step 4
   holds for that commit. On a run that passes these, the `publish` job
   waits in the environment `pypi` until a required reviewer approves
   it: once the jobs before it are green, approve it on the page of the
   run ("Review deployments"). A job that is not approved uploads
   nothing: it waits 30 days and then fails, and a rejection ends it
   sooner. An upload that PyPI refuses with `invalid-publisher` has
   uploaded nothing either: the trusted publisher at pypi.org and the
   job disagree on the repository, the workflow or the environment.
   Correct the publisher and run the failed job again, which waits for
   approval again; the tag stays. The workflow points the relative links
   of the bindings README at that tag before it builds, so the page on
   PyPI links to the guide and the crates of the release.
6. **Publish the crates** from the tagged checkout, once the run of the
   tag is green, leaf first, each waiting for the previous one's index
   entry: `marlin-field`,
   `marlin-nmea-envelope`, `marlin-nmea-0183`, `marlin-ais`, `marlin-klv`.
   `cargo publish --dry-run` works only for a crate whose dependencies
   are already on crates.io.
7. **Confirm.** crates.io reports the version for all five; docs.rs builds
   `marlin-field`, and `marlin-klv` with the three pages the Python docs
   link to (`fn.decode.html#errors`,
   `fn.precision_timestamp_us.html#errors` and `fn.packets.html`), which
   the wheel published in step 5 points at before they exist; PyPI lists
   the wheels and the sdist, and the links of its page open on the tag.

Downstream consumers (nexus, bosun) pin exact versions and migrate in
their own repos, with `docs/migration-<minor>.md` as the guide when the
release is breaking.
