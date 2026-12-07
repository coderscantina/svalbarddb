# Status

Updated 2026-12-07. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestones 01, 02, 03, 04, 05, 06, 08b and 10 merged (schema crate with kit paths and the release manifest, fixtures with a fake licensing API including `/catalog-url`, `svalbard-core` host, storage, plan, license, trust, catalog cache, sync, verify and update with self-update, `svalbard-cli` with `host`, `plan`, `activate`, `deactivate`, `sync`, `verify`, `update`, `prune`, `launch` (with `START.html` and `start/` scripts on Pro kits) and the ratatui wizard (`svalbard` or `svalbard wizard`), `svalbard-release` and the release workflow and scripts, the drive fulfillment runbook in `docs/operations/`, CI workflow; fmt, clippy and 120 tests pass on macOS arm64 with rustc 1.100.0, plus one ignored 1 GiB throughput test). Also holds the schema change for 07 (`CatalogSource` in `svalbard-schema`).
- `m01-contracts-fixtures` and `m04-sync-engine`: merged, their worktrees under `~/.t3/worktrees/svalbarddb/` are clean. Their threads can remove them.
- Wave 4: 05 and 06 are merged and their branches removed. The wizard lives in `crates/cli/src/tui/`; its kit screen shows the 05 update diff, and it does not self-update (it points to `svalbard update`).
- Wave 5: 10 is merged and its branches removed, in both repos.
- Wave 6: 11 is prepared and merged (run script [docs/operations/release-gate.md](operations/release-gate.md), [evidence](../evidence/m11-release-gate.md)), and six of its seven release blockers are fixed in both repos ([blocker fixes](../evidence/m11-release-gate.md#blocker-fixes), decision [0014](decisions/0014-launch-on-the-host.md)). The gate runs wait on Mike. Its branches and worktrees are removed.
- Both repos are on GitHub since 2026-12-07: this one public at `coderscantina/svalbarddb`, the cloud repo `~/Development/products/svalbarddb-cloud` private at `coderscantina/svalbarddb-cloud`. The CI failures of the first run (Windows clippy, macOS activation in `plan_redistributable`) are fixed on local `main`, not yet pushed. Cloud repo: 07, 08, 09 (seed catalog, now 48 entries with launch data and license files) and the cloud half of 10 (release stack, `release-publish` workflow, Stripe products script, `license-key.sh`) merged into its `main`.

## Uncommitted work

None.

## Running

None.

## Waiting on Mike

- Run `svalbard host` on a Windows or Linux machine with a discrete GPU as the second M02 reference host.
- svalbarddb.com is registered ([0012](decisions/0012-domain.md)); `catalog.`, `releases.` and `api.svalbarddb.com` serve the production stacks since 2026-12-07. SECURITY and the code of conduct point at GitHub private advisories until there is a mail address.
- `LICENSE` names Michael Wallner as licensor, as gh0st does. Say if it should be Coders Cantina.
- Production keys (key id `2026-1`) are in Secrets Manager (`coderscantina` account, eu-west-1) and in Bitwarden; their public halves are built into `crates/core/src/trust.rs` and the cloud repo, whose CDK app now deploys to eu-west-1. Delete the copies left in the macOS login Keychain when ready.
- First real release (10): add the Developer ID secrets (`APPLE_CERTIFICATE_P12`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGN_IDENTITY`, `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`) and `CLOUD_DISPATCH_TOKEN` (fine-grained, Actions read and write on the cloud repo only) to this repo; run the release workflow by hand once as a test release on all four platforms; add `Formula/svalbard.rb` to `coderscantina/homebrew-tap` after the first release. See [docs/operations/release.md](operations/release.md).
- Drives (10): a fulfillment Pro key for the flashing Mac, `scripts/stripe-products.sh test` then `live` in the cloud repo, and whether to enable Stripe Tax. Then flash one real drive with [the runbook](operations/drive-fulfillment.md).
- Decision: Windows code signing. Builds are signed only through the release manifest, so SmartScreen warns on a downloaded `svalbard.exe`. Recommendation: Azure Trusted Signing (about 10 USD a month) once there are Windows buyers; drives and `svalbard update` are not affected.
- Stripe and SES setup for 08, and whether to add a staging environment (needs staging keys). Production is deployed; the cloud repo's `docs/STATUS.md` lists what is left.
- 09: push the cloud repo and dispatch `catalog publish` with `stage=production` to publish the seed; run each reference profile offline on its machine for the `tested_profiles` evidence.
- Release gate (11): push both repos' `main` (local `main` is ahead; the cloud workspace pins the new public commit and cannot fetch it until then) so CI runs on all four platforms; then the first real release, the Stripe webhook events `checkout.session.async_payment_succeeded` and `async_payment_failed` on the live endpoint plus a licensing stack deploy, and [the run script](operations/release-gate.md) with a real Pro purchase, a 1 TB drive and both reference hosts.
- Decision (11): copyleft binaries on prebuilt drives need the source or a written offer. Recommendation: a written source offer in `LICENSES/` pointing at the pinned upstream sources, and drop the unused espeak-ng data from Kokoro ([evidence](../evidence/m11-release-gate.md#blocker-fixes)).
- Stripe acceptable use: allowed under the written policy with neutral wording for the opt-ins (11 evidence). Optionally confirm with Stripe support.
- Open product decisions: four from 09 in the [milestone index](milestones/README.md#open-decisions) (uncensored listing, MiniMax Music, maps, license calls).

## Next

01 to 10 are complete except what waits on Mike. [11 release gate](milestones/11-release-gate.md) is prepared and its code blockers are fixed: `svalbard launch` unpacks runners into the host cache and starts entries offline, Pro kits get `START.html` and `start/` scripts, v1 types ignore unknown fields, the webhook issues keys for delayed payments, and the seed catalog carries launch data and license files. Left: the first real release and the gate runs on the reference hosts (Mike), then the copyleft decision for prebuilt drives. [12 gpui app](milestones/12-gpui-app.md) waits until 11 passes. Build with `cargo +1.100.0` (see AGENTS.md gotchas).
