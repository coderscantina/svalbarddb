# M02 evidence: workspace scaffold and host detection

Source revision: branch `m02-workspace-host-detection`, code at `a196311`, merged with `main` at `93ff5c6`, plus the docs commit that adds this report. Machine: MacBookPro18,1 (M1 Pro, 32 GB), macOS 27.2.1 arm64. Toolchain: rustc and cargo 1.100.0 (`cargo +1.100.0`; the local `stable` is 1.92, below the new 1.95 minimum). Run on 2026-12-06.

## Commands

```sh
cargo fmt --all --check                                          # clean
cargo clippy --workspace --all-targets --locked -- -D warnings   # clean
cargo test --workspace --locked                                  # 46 passed, 0 failed
actionlint                                                       # clean
```

New tests: `svalbard-core` 13 unit tests (GPU classification, memory rounding, platform mapping, profile resolution and overrides, template lookup and nearest-template ranking, hidden system volumes). `svalbard-cli` 2 tests in `crates/cli/tests/host.rs` run the binary and parse `--json` as `HostProfile`.

## Reference host: this Mac

`sysctl -n hw.memsize` reports 34359738368 bytes (32 GiB). `df -h /System/Volumes/Data` reports 461 GiB total.

`svalbard host --catalog fixtures/catalog/dist/catalog-free.json`:

```
This machine
  host      badbook
  platform  macos-arm64
  ram       32 GB
  gpu       apple
  vram      none
  unified   32 GB

Profile (detected)
  id        badbook
  label     badbook
  platform  macos-arm64
  ram       32 GB
  gpu       apple
  vram      none
  unified   32 GB
  nearest   m-series-24 (M-series Mac 24GB)

Templates
  m-series-24    macos-arm64   24 GB RAM    none VRAM   24 GB unified  M-series Mac 24GB
  rtx-16-32      windows-x64   32 GB RAM   16 GB VRAM    none unified  RTX 16GB VRAM, 32GB RAM

Storage targets
  /Volumes/NASBackup         11.6 GB free of 1000.2 GB  exfat  NASBackup  removable
  /System/Volumes/Data       62.6 GB free of  494.4 GB  apfs   System
```

`svalbard host --json`:

```json
{
  "id": "badbook",
  "template": null,
  "label": "badbook",
  "platform": "macos-arm64",
  "ram_gb": 32,
  "vram_gb": null,
  "unified_gb": 32,
  "gpu": "apple"
}
```

## Acceptance criteria

| Criterion | Evidence |
| --- | --- |
| On each reference host, the profile matches the machine's real RAM and VRAM | Mac: 32 GB RAM and 32 GB unified match `hw.memsize`; Apple GPU, no dedicated VRAM. **Second reference host not verified**: no Windows or Linux machine with a discrete GPU was available. Windows and Linux detection is covered by unit tests over the readings sysinfo returns, not by real hardware. |
| `svalbard host --json` output parses as a `HostProfile` | `crates/cli/tests/host.rs` parses the detected machine and a template with overrides into `svalbard_schema::HostProfile` (`deny_unknown_fields`). |
| CI is green on all four platforms | **Not verified.** `.github/workflows/ci.yml` runs fmt, clippy, tests and `svalbard host` on macos-latest, windows-latest, ubuntu-latest and ubuntu-24.04-arm. It passes actionlint and the same commands pass locally on macOS arm64. It runs once the repo is pushed. |

## Behavior

- Detection uses sysinfo 0.40 for RAM, GPUs and disks. RAM and VRAM round up to whole GiB, since the OS reports a little less than installed. Apple silicon is `apple` with unified memory equal to RAM. Elsewhere the GPU is the known vendor ranked NVIDIA, AMD, Intel, then by dedicated memory. Dedicated memory under 1 GiB counts as an integrated carve-out (no VRAM); an Intel GPU at PCI 00:02.0 without a memory reading is integrated. Anything else stays unknown.
- `--json` fails with `could not detect <fields>; pass <flags>` when a value is unknown. The human output shows unknowns and the same message.
- `--template` describes a catalog profile instead of the machine and sets `template`; flags override on top. The nearest template is the same-platform one with the same GPU vendor that does not ask for more memory than the machine has, closest in memory.
- Volumes: mounted, writable, removable first. macOS helper volumes under `/System/Volumes` are hidden except `Data`, which stands for the read-only `/`; `/boot*` is hidden on Linux.

## Workspace changes

- Root `Cargo.toml`: members `crates/*` plus `fixtures/server`, default member `crates/cli`, release and dev profiles from gh0st, `rust-version = "1.95"` (sysinfo 0.40 needs it, and only 0.40 has GPU support), `license = "FSL-1.1-ALv2"` (the SPDX id of FSL-1.1-Apache-2.0). New workspace dependencies: `svalbard-core`, `anyhow`, `clap` 4.6, `sysinfo` 0.40 (`system`, `disk`, `gpu`).
- No schema or contract changes.

## Not verified

- Windows x64, Linux x64 and Linux arm64: builds, tests and detection on real hardware. CI has not run because nothing is pushed.
- AMD APUs with unified memory (Strix Halo) report as AMD without unified memory; pass `--unified-gb`.
