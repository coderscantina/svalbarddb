# Status

Updated 2026-12-07. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestones 01, 02, 03, 04, 05, 06, 08b and 10 merged (schema crate with kit paths and the release manifest, fixtures with a fake licensing API including `/catalog-url`, `svalbard-core` host, storage, plan, license, trust, catalog cache, sync, verify and update with self-update, `svalbard-cli` with `host`, `plan`, `activate`, `deactivate`, `sync`, `verify`, `update`, `prune` and the ratatui wizard (`svalbard` or `svalbard wizard`), `svalbard-release` and the release workflow and scripts, the drive fulfillment runbook in `docs/operations/`, CI workflow; fmt, clippy and 105 tests pass on macOS arm64 with rustc 1.100.0, plus one ignored 1 GiB throughput test). Also holds the schema change for 07 (`CatalogSource` in `svalbard-schema`).
- `m01-contracts-fixtures` and `m04-sync-engine`: merged, their worktrees under `~/.t3/worktrees/svalbarddb/` are clean. Their threads can remove them.
- Wave 4: 05 and 06 are merged and their branches removed. The wizard lives in `crates/cli/src/tui/`; its kit screen shows the 05 update diff, and it does not self-update (it points to `svalbard update`).
- Wave 5: 10 is merged and its branches removed, in both repos.
- Both repos are on GitHub since 2026-12-07: this one public at `coderscantina/svalbarddb`, the cloud repo `~/Development/products/svalbarddb-cloud` private at `coderscantina/svalbarddb-cloud`. The first CI run here fails on Windows (unused import in `svalbard-cli`, clippy) and macOS (`plan_redistributable` tests). Cloud repo: 07, 08, 09 (seed catalog, 47 entries) and the cloud half of 10 (release stack, `release-publish` workflow, Stripe products script, `license-key.sh`) merged into its `main`.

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
- Open product decisions: four from 09 in the [milestone index](milestones/README.md#open-decisions) (uncensored listing, MiniMax Music, maps, license calls).

## Next

[05 update and self-update](milestones/05-update-self-update.md) and [06 TUI wizard](milestones/06-tui-wizard.md) are complete ([05 evidence](../evidence/m05-update-self-update.md), [06 evidence](../evidence/m06-tui-wizard.md)). [10 release pipeline](milestones/10-release-fulfillment.md) is complete except what waits on Mike ([evidence](../evidence/m10-release-fulfillment.md)). [09 seed catalog](milestones/09-seed-catalog.md) is complete except the reference-host runs and the production publish (cloud repo `evidence/m09-seed-catalog.md`). [11 release gate](milestones/11-release-gate.md) is unblocked. 04 left contract requests in the [known gaps](milestones/README.md#known-gaps): a catalog field for archive extraction, and `deny_unknown_fields` on `Lock` and the catalog types against the compatibility promise. Build with `cargo +1.100.0` (see AGENTS.md gotchas).
