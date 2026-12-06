# Technical briefing

Revision 1, agreed with Mike on 2026-12-06. Nothing described here is built or measured yet.

## Product contract

**Name.** SvalbardDB, site svalbarddb.com, CLI `svalbard`, bundle ids `com.coderscantina.svalbarddb.*` ([0001](decisions/0001-name.md)).

**Audience.** People who want local AI and offline knowledge to keep working during outages, on flights, when a cloud model refuses a task, or when a model disappears from Hugging Face. v1 serves technical users through the CLI and TUI and non-developers through prebuilt drives. The gpui app comes after v1.

**Runtime shape.** One Rust binary, `svalbard`, with scriptable subcommands and an interactive TUI wizard. It reads a signed catalog, plans a kit for a storage target and one or more host profiles, downloads and verifies files onto the drive, places pinned runners per OS, copies its own builds for every supported OS onto the drive, and writes `svalbard.lock.json`. It never runs models itself.

**First release includes:**

- Host detection for the current machine (RAM, VRAM, GPU vendor, unified memory, OS, arch) and host profile templates such as "M-series 24GB" and "RTX 16GB + 32GB RAM" ([0005](decisions/0005-multi-profile-kits.md)).
- Storage targets: detect removable volumes and free space, or take a size for a kit built elsewhere.
- Slots: chat and code, uncensored chat, images, video, speech-to-text, text-to-speech, music, library (Kiwix Wikipedia, survival and medical, DevDocs, Stack Overflow, Organic Maps), tools (Ghidra, dev toolchain installers, OS recovery media).
- A kit has a language list (default: host locale plus English) that filters library ZIMs and TTS voices.
- Pro kits get a generated offline start page (`START.html`) with launch scripts per slot. `svalbard` itself never runs a model. Each slot is optional and fit-checked per profile. The picks live in the [seed catalog](contracts/catalog-seed.md).
- Pinned runners and installers per OS next to the models.
- Planner that fits selections into the drive and explains what does not fit and why.
- Sync with resume, parallel downloads, streaming sha256 verification and a LICENSES folder.
- `svalbard update` from any machine: catalog diff, delta download, self-update of the binaries on the drive and on the host ([0006](decisions/0006-self-contained-drive.md)).
- `svalbard verify` that checks every file offline against the lock file.
- Free tier with the community catalog, Pro tier unlocked by a license key ([0002](decisions/0002-pricing.md)).
- Prebuilt 1 TB drives flashed with the same tool, shipped with a Pro key.

**Out of scope for v1:**

- Running, chatting with or launching models from `svalbard` (runners do that).
- Mirroring or hosting third-party model files ([0004](decisions/0004-no-mirror.md)).
- The gpui desktop app (milestone 12, [0007](decisions/0007-cli-tui-first.md)).
- Live Hugging Face search, user-added catalog entries, a curation admin UI.
- Warehouse or 3PL integration for drives.
- Telemetry of any kind.

## Architecture

**Stack.** Rust stable, Cargo workspace copied from gh0st ([0010](decisions/0010-gh0st-template-calver.md)). ratatui for the TUI, clap for the CLI, tokio and reqwest for downloads, ed25519-dalek for signatures, serde with TOML and JSON. Versions are pinned when milestone 02 scaffolds the workspace.

**Repos** ([0008](decisions/0008-fsl-two-repos.md)):

- `coderscantina/svalbarddb`, public, FSL-1.1-Apache-2.0. Crates: `svalbard-schema` (catalog, lock, entitlement types), `svalbard-core` (detection, planner, sync, update, verify), `svalbard-cli` (binary `svalbard`, CLI and TUI), later `svalbard-app` (gpui). These docs live here and cover both repos.
- `coderscantina/svalbarddb-cloud`, private. Catalog TOML sources, the catalog build and signing pipeline, the Rust Lambdas, CDK infra. Depends on `svalbard-schema` by git tag.

**Process model.** A single short-lived CLI process. No daemon. Network is used only by `sync`, `update`, `activate` and `deactivate`. Every other command works offline.

**Cloud** ([0003](decisions/0003-signed-static-catalog.md), [0009](decisions/0009-aws-signed-entitlements.md)): S3 + CloudFront serve the free catalog, the Pro catalog behind signed URLs, and release binaries. Rust Lambdas (cargo-lambda) handle the Stripe webhook, activation, deactivation and Pro catalog URLs. DynamoDB stores licenses and activations. CDK with separate stages. Region eu-central-1, account per barkeep.

| Template pattern | Source | How SvalbardDB applies it |
| --- | --- | --- |
| Flat `crates/*` workspace, shared `[workspace.dependencies]` | gh0st | Same, with `svalbard-schema` as the contract crate other crates may only change additively |
| CLI crate plus gpui app crate on one engine | gh0st | `svalbard-cli` in v1, `svalbard-app` after v1, both on `svalbard-core` |
| Calver `release.sh`, tag check, signed and notarized release workflow, Homebrew output | gh0st | Same, plus Windows and Linux builds and publishing the self-update manifest |
| Per-worktree `CARGO_TARGET_DIR` | gh0st | Same |
| CloudFront + Lambda + DynamoDB licensing | ravn activate | Same shape, rewritten in Rust with signed offline entitlements, multi-device, stages, tests |

## Data and compatibility

- **Catalog:** compiled, signed JSON, versioned by schema version and catalog revision. See the [catalog contract](contracts/catalog.md).
- **Kit:** everything a kit needs lives on the drive, described by `svalbard.lock.json`. See the [kit layout contract](contracts/kit-layout.md).
- **Host state:** `svalbard` keeps only the entitlement token and a list of known kits in the OS config dir. Losing it loses nothing that the drive and the license key can't restore.
- **Compatibility promises:** a lock file written by any v1 release is readable by every later release. Catalog schema changes are additive within a major version. The public key that verifies catalogs and entitlements is pinned in the binary; rotation ships a new key alongside the old one before the old one retires.
- No import from other tools in v1.

## Security and privacy

- Catalog, release manifest and entitlements are signed with Ed25519. Private keys live only in the cloud repo's CI secrets and AWS, never on a developer machine in plain files, never in Git.
- Every downloaded file is checked against the catalog sha256 while streaming. A mismatch fails the file and keeps the previous version.
- Self-update verifies the release manifest signature and the binary hash before replacing anything, and keeps the previous binary until the new one runs.
- Activation sends the license key, a random device id and a device label. No email, no hardware serials, no usage data. No telemetry anywhere.
- License keys, Stripe secrets and customer emails stay in DynamoDB and Stripe. Fixtures use fake keys signed with a test key.

## Targets

Agreed with Mike:

- Platforms: macOS arm64, Windows x64, Linux x64 and arm64.
- Reference hosts: M-series Mac with 24 GB, Windows with an RTX 16 GB card and 32 GB RAM.
- Planner answers in under 200 ms for the full catalog and three profiles.
- Downloads resume after interruption, verify sha256 while streaming and saturate a 1 Gbit line.
- `svalbard update` on an unchanged kit finishes in under 5 s.
- Release gate: a 1 TB kit synced, then verified with Wi-Fi off, every slot's runner launched once with its model.
- `svalbard verify` on a full 1 TB kit stays within 10% of the drive's sequential read time.
- `svalbard` binary under 20 MB per platform.

## TUI defaults

The TUI follows the terminal's colors (no fixed palette), works at 80x24, and every wizard step has a CLI flag equivalent so the wizard is never the only way. Screenshots for evidence are taken at 120x36. The gpui app gets its own `docs/design.md` in milestone 12, written with the `app-design` skill.

## Release

- License: FSL-1.1-Apache-2.0 for the public repo. The cloud repo is private.
- Pricing: free CLI and community catalog. Pro is 19.90 EUR once with lifetime catalog updates. A prebuilt 1 TB SSD is 199 EUR and includes a Pro key. Stripe is the merchant of record.
- Distribution: GitHub releases, Homebrew tap, and the release bucket behind CloudFront for self-update. macOS builds signed and notarized.
- Versioning: calver as in gh0st.
- Drives are flashed by hand with `svalbard` from a template profile, following the runbook from milestone 10.
