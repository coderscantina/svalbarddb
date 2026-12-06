# M04 evidence: sync engine

Source revision: branch `m04-sync-engine`, code at `64615c0`, merged with `main` (milestones 03 and 08b) at `9d194a9`, plus the docs commit that adds this report. Machine: MacBookPro18,1 (M1 Pro, 32 GB), macOS 27.2.1 arm64, internal APFS SSD. Toolchain: rustc and cargo 1.100.0 (`cargo +1.100.0`). Run on 2026-12-06.

## Commands

```sh
cargo fmt --all --check                                          # clean
cargo clippy --workspace --all-targets -- -D warnings            # clean
cargo test --workspace --locked                                  # 73 passed, 1 ignored (throughput)
cargo test -p svalbard-core --release --test throughput -- --ignored --nocapture
```

New tests:

- `crates/core/tests/sync.rs` (6): a planned kit syncs and verifies, a cut download resumes from its partial file, corrupt bytes are retried and never replace a file, a 404 fails one file only, a new plan keeps what the kit holds, a plan for another catalog revision is refused.
- `crates/core/tests/verify.rs` (1): missing, corrupt and extra files are reported with the fixture server stopped.
- `crates/core/tests/throughput.rs` (1, ignored): 1 GiB through the full sync path.
- `crates/cli/tests/sync.rs` (1): `svalbard sync` is killed mid-file, rerun, resumes, and `svalbard verify` passes after the server is gone.
- `crates/schema/tests/contracts.rs` (1): catalog files map to the kit layout paths.
- `svalbard-core` unit test: lock paths cannot leave the kit.

## Acceptance criteria

| Criterion | Result | Evidence |
| --- | --- | --- |
| Killing a sync mid-file and restarting resumes from the partial file and finishes with all hashes matching | Pass | `a_killed_sync_resumes_and_the_kit_verifies_offline`: the 256 KiB ZIM is served at 32 KiB/s, the `svalbard` process is killed once at least 64 KiB sit in `.svalbard/partial/`, the rerun prints `resuming <path> at …`, sends `Range: bytes=<n>-`, and `verify` reports every file ok. `resumes_a_cut_download_from_its_partial_file` checks the same at the engine level with a connection cut after 100 000 bytes: the next run starts at exactly 100 000. |
| A corrupted fixture file fails, is retried, and never replaces a good file | Pass | `corrupt_bytes_are_retried_and_never_replace_a_good_file`: with `retries = 2` the server sees 3 requests, two `Retry` events fire, the file fails with a sha256 mismatch, stays `pending`, and the older copy at its path keeps its bytes. The other file of the plan is `present`. |
| A 404 for one file fails that file and leaves the rest of the kit complete and valid | Pass | `a_missing_file_fails_alone_and_leaves_a_valid_kit`: one request for the 404 (not retried), the other two files present, `verify` valid with the failed file listed as pending. |
| Downloads from a local server saturate a 1 Gbit link (throttled local server) | Pass | See throughput below: 124.3 MB/s of 125 MB/s (99.5%). Unthrottled the engine reaches 634 MB/s, about 5 Gbit/s. |
| `svalbard verify` passes with networking disabled | Pass, by construction and test | `verify` has no network code: it reads the lock and the files. Both verify tests run after the fixture server is dropped. Not run with Wi-Fi switched off on this machine. |

## Throughput

`cargo test -p svalbard-core --release --test throughput -- --ignored --nocapture`, one 1 GiB file from a local HTTP server in the test, written to the internal SSD with streaming sha256 and the lock write:

```
unthrottled: 634 MB/s
throttled to 1 Gbit/s: 124.3 MB/s, 99.5% of the link
test saturates_a_gigabit_link ... ok
```

## Demo

Plan from the 03 planner, sync from the fixture server on port 8765, then verify with the server stopped:

```
$ svalbard plan qwen3.8-4b wikipedia-en --catalog fixtures/catalog/dist/catalog-free.json \
    --template m-series-24 --template rtx-16-32 --capacity 1GB --json > plan.json
$ svalbard sync --kit kit --plan plan.json --catalog-url http://127.0.0.1:8765/catalog-free.json
8 files to download, 271.9 kB
done     models/chat/qwen3.8-4b/q8-0/qwen3.8-4b-q8_0.gguf
done     runners/windows-x64/llama-cpp/b5123/llama-b5123-bin-windows-x64.zip
...
Downloaded 8 files, 271.9 kB in 0.1 s, 2.9 MB/s
No svalbard build in bin/ for windows-x64. Run sync from a machine of that platform to add it.
$ svalbard verify --kit kit
8 files ok (271.9 kB), 0 missing, 0 corrupt, 0 pending, 0 extra
```

The kit then holds `svalbard.lock.json`, `README.txt` (start command per platform, entries on the kit), `LICENSES/<entry>.txt`, `bin/macos-arm64/svalbard`, the files under `models/`, `library/` and `runners/<platform>/`, and the verified catalog with its signature in `.svalbard/`.

## Behavior

- `svalbard sync --kit <dir> [--plan <file>] [--catalog-url <url>]`: a plan is the full lock `svalbard plan --json` prints. Applying it to a kit with a lock keeps the kit id and creation time, marks planned files that are already present as present, and keeps present or kept files the plan drops.
- The catalog comes from `--catalog-url` (with `<url>.sig`), verified against the built-in keys and cached on the kit at `.svalbard/catalog-<tier>.json`. Without the flag the cached catalog is read and verified again. The plan's catalog tier and revision must match.
- Each pending file downloads into `.svalbard/partial/<sha256>`, resumes with a range request, is hashed while streaming and renamed into place only when size and sha256 match. A pending file already in place with the right hash is recorded without a download.
- 8 downloads at once, 4 per host. Network errors, 5xx, 408, 429, 416 and hash or size mismatches retry 3 times with growing delay; other 4xx and disk errors fail at once. The lock is written through a temp file and a rename after every finished file.
- `svalbard verify --kit <dir>` rehashes every present and kept file sequentially with a 1 MiB buffer and reports missing, corrupt (size, hash, unreadable, unsafe path) and extra files. Extra skips the paths svalbard writes itself (`bin/`, `LICENSES/`, `README.txt`, `START.html`, `start/`, `.svalbard/`) and hidden or OS folders.
- `svalbard host --catalog` and `svalbard plan --catalog` read only signed catalogs: the `.sig` next to the file must verify, for example a kit's `.svalbard/catalog-free.json`.

## Interface and contract changes

- `svalbard-schema` (additive): `variant_dir`, `KitFile` and `Catalog::kit_files()` place catalog files on the kit per the kit layout contract; `Slot::as_str`, `Platform::as_str` and `Platform::ALL`. The planner now uses `variant_dir` instead of its private copy. No contract text changed.
- `svalbard-core`: new `catalog`, `sync` and `verify` modules. `trust.rs` (merged with 08b's) keeps a `PRODUCTION_KEYS` list for the production key.
- Workspace dependencies unchanged. `svalbard-core` turns on tokio `sync`, `io-util` and `rt-multi-thread`; `svalbard-cli` uses `reqwest` and tokio.

## Not verified

- `svalbard verify` with networking switched off at the OS level; it was run with no server and has no network code.
- Archive extraction for runners: the catalog has no field that says which archives to extract, so runner archives are placed as downloaded under `runners/<platform>/`. Needs an additive catalog field (contract owner).
- `LICENSES/<entry>.txt` holds the license id, link, upstream and redistribution flag, plus the paths of license files shipped with the entry, not the full license text. The catalog carries no license text.
- `bin/` holds only the running binary for its own platform. Builds for the other platforms wait for milestone 10's release manifest; sync reports which are missing.
- Throughput was measured on an internal SSD. A USB drive's write speed will cap real kits below the link speed.
- Pro catalogs: sync takes a catalog URL but does not yet ask the licensing API (`POST /catalog-url`) for the signed Pro URL.
- Windows and Linux: built and tested on macOS arm64 only.
