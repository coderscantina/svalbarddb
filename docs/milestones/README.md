# Implementation milestones

Mark a milestone complete only after its acceptance criteria pass and an evidence report is linked here.

## Sequence and gates

| ID | Milestone | Dependencies | Owner | Status |
| --- | --- | --- | --- | --- |
| [01](01-contracts-fixtures.md) | Contracts and fixtures | none | Contract owner | Complete, [evidence](../../evidence/m01-contracts-fixtures.md) |
| [02](02-workspace-host-detection.md) | Workspace scaffold and host detection | 01 | Client engineer | Complete except the second reference host and CI on four platforms, [evidence](../../evidence/m02-workspace-host-detection.md) |
| [03](03-planner.md) | Planner | 01, 02 | Client engineer | Complete, timing verified on one Mac only, [evidence](../../evidence/m03-planner.md) |
| [04](04-sync-engine.md) | Sync engine | 01, 02 | Client engineer | Complete, verified on one Mac only, [evidence](../../evidence/m04-sync-engine.md) |
| [05](05-update-self-update.md) | Update and self-update | 03, 04 | Client engineer | Complete, verified on one Mac only, [evidence](../../evidence/m05-update-self-update.md) |
| [06](06-tui-wizard.md) | TUI wizard | 03, 04 | Client engineer | Complete, verified on one Mac only, [evidence](../../evidence/m06-tui-wizard.md) |
| [07](07-catalog-pipeline.md) | Catalog pipeline | 01 | Cloud engineer | Complete except the AWS deploy, staging key and S3 publish (Mike), evidence in the cloud repo at `evidence/m07-catalog-pipeline.md` |
| [08](08-licensing-service.md) | Licensing service | 01 | Cloud engineer | Complete except the AWS deploy, staging token and Stripe and SES setup (Mike), evidence in the cloud repo at `evidence/m08-licensing-service.md` |
| [08b](08-licensing-service.md) | Licensing client: work item 4 of 08 (`crates/core/src/license/`, `activate` and `deactivate`) in this repo | 01, 02 | Client engineer | Complete except a staging token, [evidence](../../evidence/m08b-licensing-client.md) |
| [09](09-seed-catalog.md) | Seed catalog and tested profiles | 07, seed catalog settled | Curator | Complete except the reference-host runs and `tested_profiles` (Mike's machines) and the production publish (Mike), evidence in the cloud repo at `evidence/m09-seed-catalog.md` |
| [10](10-release-fulfillment.md) | Release pipeline and drive fulfillment | 05, 07, 08, 08b | Release owner | Complete except the first real release (push, Developer ID secrets, release stack deploy, Stripe live setup: Mike), self-update verified on macOS only, [evidence](../../evidence/m10-release-fulfillment.md) |
| [11](11-release-gate.md) | Integrated release gate | all of 01 to 10 | Release owner | Prepared, not run: run script, target checklist, Stripe check and blocker review done; six of seven release blockers fixed, the first real release and the runs need Mike, [evidence](../../evidence/m11-release-gate.md) |
| [12](12-gpui-app.md) | gpui app (post-v1) | 11 | Client engineer | Not started |

01 starts alone. Once it lands, 02, 07 and 08 run in parallel (02 in the public repo, 07 and 08 in the cloud repo `~/Development/products/svalbarddb-cloud`). 08 there covers the cloud side; its client side runs as 08b in this repo once 02 lands, against a fake API. Cloud milestones keep their evidence in the cloud repo's `evidence/`. After 02, 03 and 04 run in parallel. 05 and 06 run in parallel once 03 and 04 land. 09 runs as soon as 07 lands and the seed catalog is settled.

## Open decisions

None.

Settled by Mike on 2026-12-08:

- License calls for prebuilt drives, in [0015](../decisions/0015-third-party-licenses-on-drives.md): the Ubuntu ISO stays on drives, LTX-2.3 is download only, iFixit and zimgit stay download only as personal use, the CUDA runtime ships with NVIDIA's EULA, and `--redistributable-only` refuses the uncensored opt-ins. Done.
- Drive VAT: register in Austria in Stripe Tax before the first drive sells, OSS once EU sales pass 10k EUR. Mike's step in the Dashboard.
- Production only, no staging environment for now.
- Stripe acceptable use: rely on the written policy with neutral wording, no ticket to Stripe support.

Settled by Mike on 2026-12-07:

- Uncensored entries stay listed, Pro and opt-in. `qwen3.8-27b-abliterated` stays `redistributable = false`, so it only ever downloads from upstream.
- Music: replace MiniMax Music 3 with ACE-Step 1.5 (MIT). Not done yet.
- Maps: the 67 GB VersaTiles world file for v1. Organic Maps per-country files once a desktop viewer exists.
- Wikipedia size: the planner or wizard prefers nopic library variants on small drives; the catalog keeps strongest first. Not done yet.
- Copyleft on prebuilt drives: a written source offer in `LICENSES/` pointing at the pinned upstream sources, and drop the unused espeak-ng data from Kokoro. Done: sync writes `LICENSES/SOURCE-OFFER.txt` on kits with GPL-family entries, and Kokoro is English and Chinese only.
- Windows code signing: skipped. SmartScreen warns on a downloaded `svalbard.exe`; drives and `svalbard update` are not affected.
- `LICENSE` licensor is Coders Cantina. Done.

## Known gaps

The release-blocker review and the fixes are in the [11 evidence](../../evidence/m11-release-gate.md#blocker-fixes). Entries marked "Release blocker (11)" must be fixed or waived by Mike before launch.

- From 09: the contract says `license` is an SPDX id, but Kokoro needs an expression (`Apache-2.0 AND GPL-3.0-or-later`); the fit rule cannot express VRAM plus RAM; the planner defaults to `wikipedia-en/maxi` (127 GB) on a 256 GB drive; the fixture `tool/ghidra` names Temurin 21, Ghidra 12.2 needs 25.
- Contract request from 08 for `docs/contracts/entitlement.md` (additive): the API error codes that the cloud repo's `docs/licensing.md` defines. 08b reads `active_devices`; 05 added `sig_url` to `/catalog-url` and its client.
- `revision` is an unchecked string. `minimum_client` is compared as a calver version since 05.
- M02 was verified on one Mac only. Windows and Linux detection, and CI on all four platforms, run once the repo is pushed and a second reference host is available.
- `svalbard deactivate` frees only the current device. A lost device needs its `device_id`, which the `409 device_limit` answer does not carry.
- No command shows license status yet; `svalbard_core::license::access` decides it for later milestones.
- `svalbard sync` takes a catalog URL and does not ask the licensing API for the Pro one; `svalbard update` does (04, 05).
- `svalbard sync` puts only the running binary in `bin/`. `svalbard update` fills every kit platform from the release manifest, which 10 publishes once the release stack is deployed (05, 10).
- A lock `selection` cannot pin a variant, so the planner's "smaller variant" suggestion cannot be acted on yet. It needs an optional variant on `Selection`, an additive schema change (03).
- `svalbard plan` estimates `svalbard` build sizes from the running binary until the release manifest gives real ones (05, 10), and plans against the target volume's capacity, not its free space.
- Self-update on Windows (renaming the running `svalbard.exe`) is untested (05).
- The wizard's review commands cannot reproduce a plan from the Pro catalog: `svalbard plan` and `sync` take a catalog URL but cannot ask the licensing API for the short-lived Pro one. The review step says so (06).
- When a library entry vanishes, `update::diff` lists its runner files as "kept, no longer planned", which makes the wizard's update screen and `svalbard update` noisy (06, 05).
- The wizard was checked at 80x24 in a real terminal on macOS only; Windows and Linux terminals are unverified (06).
- Release blocker (11): the release workflow's Windows and Linux builds and its test release have never run: the repo is not pushed (10).
- Windows builds are not Authenticode-signed; only the release manifest signs them. SmartScreen warns on a downloaded `svalbard.exe` (10).
- Release builds made with the `test-key` feature trust the public fixture key. Only the manual test release uses it, and `scripts/release-build.sh` refuses it on a tag (10).
- `scripts/stripe-products.sh` and the cloud `release-publish.sh` need bash 4.4 or newer, not macOS `/bin/bash` 3.2 (10).
- The planner and sync store a file once per entry and platform even when it is the same file: the ISOs per platform, the Qwen 3 text encoder in Flux and Z-Image, the Ghidra zip. About 17 GB extra on the 1 TB gate kit (11).
- Release blocker (11), prebuilt drives only: copyleft binaries (Git for Windows, Ventoy, the ISOs, Kiwix, ComfyUI, espeak-ng data in Kokoro, Temurin, Ghidra's GPL parts) need the source or a written offer with commercial copies. Mike's call; recommendation in the 11 evidence.
- `svalbard launch` has run on macOS only; the Windows `.cmd` scripts, Windows paths and every Windows and Linux runner build are checked by archive listing, not by a run (11).
- Handy, and the Node, Python, Rust and Git installers on macOS and Windows, need manual steps after `svalbard launch` opens them; web UIs need the browser opened by hand (11).
- Kokoro ships espeak-ng data that sherpa-onnx 2.0.3 no longer reads; dropping it removes a GPL component (11).
- The license-file rule runs in `catalog-build check` only, not in source validation, because the public fixture catalog has no license files (11).
