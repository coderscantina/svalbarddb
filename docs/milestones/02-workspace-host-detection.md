# Milestone 02: Workspace scaffold and host detection

## Outcome

The workspace has the gh0st shape with `svalbard-core` and `svalbard-cli`, CI runs checks on all four platforms, and `svalbard host` prints the current machine as a host profile and lists templates and storage targets.

## Dependencies and ownership

Requires 01. Client engineer owns the root `Cargo.toml`, `crates/core/src/host/`, `crates/core/src/storage/`, `crates/cli/`, `.github/workflows/ci.yml`, `rustfmt.toml`, `LICENSE`, `README.md`. Repo files follow the b10cks house set (CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, CHANGELOG).

## Work

1. Copy the gh0st workspace layout from the pinned source ([decision 0010](../decisions/0010-gh0st-template-calver.md)) and add `crates/core` and `crates/cli` with binary `svalbard`. Add the FSL-1.1-Apache-2.0 license.
2. Detect RAM, GPU vendor, dedicated VRAM, unified memory, OS and arch on macOS, Windows and Linux. Unknown values are reported as unknown, never guessed.
3. List mounted volumes with capacity, free space and removable flag.
4. Match a detected machine to the nearest catalog template and allow overrides by flag.
5. CI: fmt, clippy and tests on macOS arm64, Windows x64, Linux x64 and Linux arm64.

## Acceptance criteria

- On each reference host, the profile matches the machine's real RAM and VRAM.
- `svalbard host --json` output parses as a `HostProfile` from the schema crate.
- CI is green on all four platforms.

## Evidence and handoff

Report at `evidence/m02-workspace-host-detection.md` with the output from both reference hosts. Consumed by 03 to 06.
