# M05 evidence: update and self-update

Source revision: branch `m05-update-self-update` at `9786480` (foundation `94b4590`, catalog update `718c0f2`, self-update `fc17b8e`, end-to-end test `ae5d7cb`, merged with `main` at `c8db75d`), plus the docs commit that adds this report. Machine: MacBookPro18,1 (M1 Pro, 32 GB), macOS 27.2.1 arm64, internal APFS SSD. Toolchain: rustc and cargo 1.100.0 (`cargo +1.100.0`). Run on 2026-12-06.

## Commands

```sh
cargo fmt --all --check                                  # clean
cargo clippy --workspace --all-targets -- -D warnings    # clean
cargo test --workspace --locked                          # 89 passed, 1 ignored (M04 throughput)
```

Follow-ups on 2026-12-07, on `main` after milestone 10 merged: one download per build in self-update, signed query strings left out of catalog errors, and a test for the second planner pass. The same three commands: fmt and clippy clean, 105 passed, 1 ignored.

New tests:

- `crates/core/tests/update.rs` (3): a new file version is the only download; files the new plan drops are kept with their reason (vanished, deprecated, gone from the catalog, no longer planned); kept files still take their space in the new plan, so a drive full of a vanished entry gets no new file (the test fails with the second planner pass switched off).
- `crates/core/tests/release.rs` (4, Unix): a release installs at the kit build, a missing kit build and the host binary with one download per build and keeps `svalbard.previous`, and a second run downloads nothing; a tampered manifest is refused; a tampered binary is refused and the old one still runs; a build that answers `--version` wrongly is rolled back.
- `crates/cli/tests/update.rs` (6): an unchanged kit updates in under 5 s; a vanished entry is kept until `prune --yes`; a catalog for a newer client with no newer release changes nothing; a catalog for a newer client updates svalbard first; a Pro kit updates with only the drive's token; a revoked Pro token is refused.
- Unit tests: `Version` parsing and order, `.previous` naming, package manager detection, catalog download errors that leave out a signed query string. The release manifest example in `docs/contracts/release.md` round-trips through `ReleaseManifest`.
- Changed: the M04 test `a_new_plan_keeps_dropped_files_as_kept` now expects status `kept`.

## Acceptance criteria

| Criterion | Result | Evidence |
| --- | --- | --- |
| Updating an unchanged fixture kit finishes in under 5 s | Pass | `an_unchanged_kit_updates_in_well_under_5_s` asserts it on the second `svalbard update`. Demo below: 0.04 s wall time. |
| Changing one fixture file's version downloads only that file | Pass | `a_new_file_version_is_the_only_download`: the diff has one changed file and the other files unchanged, the sync downloads only that path, and the server sees one request for the new blob. |
| A `vanished` entry stays on the kit and is reported as kept | Pass | `a_vanished_entry_is_kept_until_pruned`: the ZIM keeps its bytes, its lock status becomes `kept`, the output lists its path with "kept, no longer available upstream". `prune` lists it, `prune --yes` deletes it and its empty directories and leaves the other files. |
| A tampered release manifest or binary is refused and the old binary keeps working | Pass | `refuses_a_tampered_manifest` (bytes changed after signing, and a manifest signed with another key) and `refuses_a_tampered_binary_and_keeps_the_old_one` (old build byte-identical and answers `--version`, no `.previous` or `.tmp` left). |
| `minimum_client` above the running version triggers self-update before the catalog applies | Pass | `a_catalog_for_a_newer_client_updates_svalbard_first`: the real `svalbard` runs from the kit's `bin/<platform>/`, the catalog needs the next version, a signed release offers it. The old build replaces itself, keeps itself as `svalbard.previous`, starts the new build with the same arguments and `SVALBARD_SKIP_SELF_UPDATE=1`, and exits with its code. Lock and cached catalog are byte-identical afterwards: the old build applied nothing. `a_catalog_for_a_newer_client_changes_nothing` covers the case with no newer release: the update fails and names both versions. |

## Demo

Fixture server on port 8766, a planned and synced free kit, then an update with no release published:

```
$ svalbard update --kit kit --catalog-url http://127.0.0.1:8766/catalog-free.json --release-url http://127.0.0.1:8766/release.json
warning: skipped the svalbard update check: downloading http://127.0.0.1:8766/release.json: HTTP 404 Not Found
Catalog 2026.12.06.1 -> 2026.12.06.1
Added: 0 files, 0 B
Changed: 0 files, 0 B
Kept: 0 files, 0 B
Unchanged: 5 files, 267.7 kB
  models/chat/qwen3.8-4b/q8-0/qwen3.8-4b-q8_0.gguf  1.6 kB
  ...
To download: 0 files, 0 B
Downloaded 0 files, 0 B in 0.0 s, 0 B/s
The kit is at catalog 2026.12.06.1.
0.039 total
$ svalbard prune --kit kit
No kept files on the kit.
```

## Behavior

- `svalbard update --kit <dir> [--catalog-url <url>] [--api <url>] [--release-url <url>] [--dry-run]`: fetches and verifies the catalog for the lock's tier, runs the self-update step, refuses a catalog whose `minimum_client` is above the running build, re-plans the lock's `selection` with the planner and prints the diff (added, changed, kept with reason, unchanged, download total). `--dry-run` stops there. Otherwise it caches the catalog on the kit, writes the new lock and downloads with the sync engine.
- Free kits read `--catalog-url` or `https://catalog.svalbarddb.com/catalog-free.json`. Pro kits send the token (config dir first, then the kit's `.svalbard/entitlement.json`, so a machine that never activated works from the drive) to `POST /catalog-url` and fetch the returned `url` and `sig_url`. A revoked license, from the API or the kit's cached catalog, stops a Pro update and leaves the kit as it is. A catalog that revokes the key plans without Pro entries; their files are kept.
- The new lock keeps the full old `selection`, so a vanished entry or a revoked Pro entry stays selected and returns if it comes back. Files the plan drops become `kept` (also through `svalbard sync --plan`), and kept bytes raise the planner's reserve for a second pass so the plan does not count on space they occupy.
- The running binary is copied to `bin/<platform>/` only when the kit has no build for that platform, so an older host never overwrites a newer kit build.
- Self-update: `release.json` and `.sig` are verified before parsing. Targets are the kit's `bin/<platform>/svalbard[.exe]` for every kit platform and the host binary, unless the host binary is a kit build or Homebrew or Nix owns it (the CLI prints the package manager advice). A target is replaced only when the release is newer than the running build or the kit has no build there, after size and sha256 match; the old file stays as `svalbard.previous`. Each build is downloaded once: the host binary copies the kit's verified build of its platform and checks the copy again. On the running platform the new build must answer `svalbard <version>` or the previous one moves back. A failed manifest check is a warning and the update goes on with the running build.
- `svalbard prune --kit <dir> [--yes]` lists kept files and their total; `--yes` deletes them, removes empty directories up to the kit root and drops them from the lock.

## Interface and contract changes

- New contract `docs/contracts/release.md` and `ReleaseManifest`, `ReleaseBuild`, `sign_release` and `verify_release` in `svalbard-schema` (additive). The manifest types do not use `deny_unknown_fields`, because old builds read the manifest to update themselves. Milestone 10 publishes it.
- `docs/contracts/entitlement.md`: `/catalog-url` returns `sig_url` too, as the cloud repo's licensing service already does.
- `svalbard-core`: new `update` module (`fetch_catalog`, `check_minimum_client`, `diff`, `Diff`, `Kept`, `KeptReason`, `apply`, `prune`, `Version`) and `update::release` (`fetch`, `targets`, `install`, `previous_path`) for the TUI; `catalog::fetch_signed`, `catalog::DEFAULT_CATALOG_URL`, `license::Api::catalog_url`, `license::pro_token`, `sync::binary_path`. `apply_plan` now marks dropped files `kept`.
- Catalog download errors name the URL without its query string and drop the URL from the underlying HTTP error, so a signed Pro catalog URL never reaches a terminal or log.
- Fixtures: `FixtureServer::publish(path, bytes)` serves a body a test made; the fake licensing API answers `POST /v1/catalog-url`.
- `svalbard-cli`: `update` and `prune` subcommands; `main` returns an exit code so update can pass on the new build's. `sha2` added as a dev-dependency.

## Not verified

- Windows: renaming a running `svalbard.exe` to `svalbard.previous.exe` and the hand-over are untested. The `.exe` naming has a unit test.
- Linux: built and tested on macOS arm64 only.
- The production URLs `https://catalog.svalbarddb.com/catalog-free.json` and `https://releases.svalbarddb.com/release.json` are provisional. Milestones 07 and 10 deploy the buckets; until then a production update fails on the catalog and warns on the release check.
- Release builds trust no key until the production public key is built in, so a release build refuses every catalog and manifest.
