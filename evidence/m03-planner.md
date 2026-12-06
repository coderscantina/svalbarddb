# M03 evidence: planner

[Milestone 03](../docs/milestones/03-planner.md): given a catalog, host profiles, a storage target and a selection, plan which variant each profile gets, the total size with runners and `svalbard` builds per platform, and what does not fit and why.

Source revision: branch `m03-planner` from `main` at `b55aa71`, merged with `main` at `0c4ce0b` (08b), plus the commit that adds this report. Machine: MacBookPro18,1 (M1 Pro, 32 GB), macOS 27.2.1 arm64. Toolchain: rustc and cargo 1.100.0. Run on 2026-12-06.

## What was added

- `svalbard-core::plan` (`crates/core/src/plan/`): `plan(&Input) -> Plan`, a pure function of the catalog, profiles, extra platforms, storage, selection, kit languages, Pro access and the size of one `svalbard` build. `hardware_fits` is the hardware half of the [fit rule](../docs/contracts/catalog.md#fit-rule); the runner half (a listed runner, offered, whose newest variant has a build for the profile's platform) lives in the planner.
- Per selection and profile, the first fitting variant in catalog order. Model and library files are unique by kit path across profiles and items. Each runner a pick needs ships for every kit platform it has a build for, tools likewise. `svalbard` builds count once per kit platform.
- Items are placed greedily in selection order. One that exceeds the space left is `TooBig` with the bytes it needs and the bytes left, plus suggestions: the smallest fitting variants when they fit, and the smallest placed item whose removal makes room (counting only files the item does not need itself). `Plan::needed_capacity_bytes` names the drive that holds everything that fits the hardware.
- Hidden from new plans: `deprecated`, `vanished`, Pro entries without Pro access, entries that share no kit language, runners, unknown ids and slot mismatches.
- `Plan::lock` writes a complete `Lock` for a new kit: the placed selection and files (all `pending`), profiles, storage, languages, catalog ref and client platforms. M04 asked for this shape so `svalbard sync --plan` reads it directly.
- `svalbard plan <ENTRY>... --catalog FILE [--profile FILE]... [--template ID]... [--extra-platform P]... (--capacity SIZE | --target PATH) [--reserve SIZE] [--lang L]... [--json]`. Without profiles or templates it plans for this machine. Reserve defaults to 2% of capacity, languages to the locale's plus `en`. Pro access comes from 08b's `license::access` (config dir and the `--target` kit). Exit status 1 when an entry is not on the kit.

## Commands

```sh
cargo +1.100.0 fmt --all --check                                  # clean
cargo +1.100.0 clippy --workspace --all-targets -- -D warnings    # clean
cargo +1.100.0 test --workspace                                   # 63 passed, 0 failed
cargo +1.100.0 test --release -p svalbard-core quickly -- --nocapture
```

New tests in `crates/core/src/plan/tests.rs` (6) and one for size parsing in `crates/cli/src/plan.rs`.

## Acceptance criteria

| Criterion | Evidence |
| --- | --- |
| Two fixture profiles with different memory classes pick different chat variants and list shared files once | `two_profiles_get_different_chat_variants_and_share_files_once`: `m-series-24` gets `qwen3.8-27b` `q4-k-m` through 24 GB unified memory, `rtx-16-32` gets `q3-k-m` (16 GB VRAM; its 32 GB RAM would allow `mlx-4bit`, but `mlx-lm` has no Windows build). `qwen3.8-4b` `q8-0`, `wikipedia-en` `nopic` and the llama.cpp builds appear once each, and every kit path is unique |
| A selection that exceeds the drive explains which item does not fit and by how much | `an_item_that_exceeds_the_drive_says_by_how_much_and_what_would_help`: `qwen3.8-27b` needs 9040 bytes with 5000 left; suggests `q3-k-m` for both profiles (3420 bytes) or dropping `wikipedia-en` (frees 266644). Dropping `qwen3.8-4b` is not suggested because the 27B model needs its llama.cpp builds too. CLI run below |
| The generated large catalog with three profiles plans in under 200 ms | `plans_the_generated_large_catalog_with_three_profiles_quickly`: 5000 model entries over 12 runners, three variants each, every entry selected, Mac 36 GB, RTX 16/32 and a 16 GB CPU Linux box, a drive with room for about a third. **41 ms** in release (37 ms on a second run), 148 ms in a debug build. The test asserts the 200 ms limit only in optimized builds |

CLI against the fixture catalog, with capacity set to the two `svalbard` debug builds plus the first two items plus 5000 bytes:

```
$ svalbard plan --catalog fixtures/catalog/dist/catalog-free.json --template m-series-24 --template rtx-16-32 \
    --capacity 9531136 --reserve 0 --lang en qwen3.8-4b wikipedia-en qwen3.8-27b
Kit for 2 profiles on macos-arm64, windows-x64

  slot     entry        m-series-24        rtx-16-32                  adds
  chat     qwen3.8-4b   q8-0 (llama-cpp)   q8-0 (llama-cpp)         5.3 KB
  library  wikipedia-en nopic (kiwix)      nopic (kiwix)          266.6 KB
  chat     qwen3.8-27b  q4-k-m (llama-cpp) q3-k-m (llama-cpp) does not fit
  svalbard 2 builds                                                 9.3 MB

Uses 9.5 MB of 9.5 MB (9.5 MB drive, 0 B reserved)

Does not fit
  chat qwen3.8-27b needs 9.0 KB, 5.0 KB left: 4.0 KB short
    a smaller variant fits: q3-k-m on m-series-24, q3-k-m on rtx-16-32, needs 3.4 KB
    dropping library wikipedia-en frees 266.6 KB
  A 9.5 MB drive holds all of it.
Error: 1 of 3 selected entries are not on the kit
```

With the Pro catalog, `z-image-turbo` and `ghidra` show "needs Pro" until `svalbard activate SVAL-VA1D-TEST-0007` runs against `svalbard-fixtures serve`; then both plan (`fp8 (comfyui)` and `11.4`). `--json` prints a lock that parses as `svalbard_schema::Lock`. `--target` on the startup disk resolves to the APFS `Data` volume, and `--profile` reads `svalbard host --json` output.

## Interface for 04, 05 and 06

- `svalbard_core::plan::{plan, Input, Plan, Item, Pick, Outcome, Hidden, Suggestion, hardware_fits}` and `Plan::lock(&input, kit_id, now, client_version)`.
- The planner keeps a private `variant_dir(slot, entry, variant, platform)`. M04 adds the same function to `svalbard-schema`; whoever merges second switches the planner to it.
- No contract or schema change.

## Not verified

- Timing on a second reference host or CI runner. Only this Mac.
- `svalbard` build sizes are estimated from the running binary. Real sizes come with the release manifest (05, 10).

## Known gaps

- A lock `selection` cannot pin a variant, so the "smaller variant" suggestion is advice the user cannot act on yet. Acting on it needs an optional variant on `Selection`, an additive schema change for the contract owner. Proposed, not made.
- `--target` plans against the volume's capacity, not its free space. Other data on the drive is not counted.
- `svalbard plan --catalog` reads an unverified catalog file, as `svalbard host` does. 04 switches both to the verified, cached catalog.
