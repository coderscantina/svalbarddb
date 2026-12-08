# Status

Updated 2026-12-08. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestones 01 to 06, 08b and 10 merged, 11 prepared, plus decision [0015](decisions/0015-third-party-licenses-on-drives.md) (license calls for prebuilt drives, `--redistributable-only` refuses the uncensored opt-ins). Pushed up to ede83ed; 60e09ee and 79dfc25 (0015) are local only. CI is green on all four platforms since 5e111fb.
- `milestone/11-followups`: the work after 11 that needs nothing from Mike, waves 7 to 9, in both repos. Checks pass (fmt, clippy on the workspace, all tests on macOS arm64 with rustc 1.100.0). Waits for Mike's go to merge into `main`. It holds:
  - The planner steps library entries down to smaller variants when the selection does not fit (nopic on small drives).
  - A lock `selection` can pin a variant (`svalbard plan entry:variant`, `v` in the wizard), additive in `svalbard-schema` and the kit layout contract.
  - `svalbard sync` and `svalbard plan` get the Pro catalog through the licensing API; the wizard's review commands reproduce a Pro plan.
  - `svalbard license` shows license status offline.
  - `svalbard update` and the wizard show kept files as one line per entry.
  - `svalbard launch` opens a runner's web UI once it answers (`open` on builds, additive; `--no-open`).
  - The `409 device_limit` answer lists device ids (additive in the entitlement contract), and `svalbard deactivate --device <id> --key <key>` frees a lost device.
  - Doc fixes: stale known gaps, the seed contract's music and uncensored lines.
- Cloud repo `~/Development/products/svalbarddb-cloud`: `main` is 31 commits ahead of `origin/main`; its `milestone/11-followups` adds ACE-Step 1.5 in place of MiniMax Music 3, `catalog-build check` rules (Range resume, moving refs, file paths) and device ids on the 409. See its `docs/STATUS.md`.
- No task branches or worktrees in either repo.

## Uncommitted work

None.

## Running

None.

## Waiting on Mike

- Merge `milestone/11-followups` into `main` in both repos (recommended: yes, checks pass), then push both repos. The cloud workspace pins public 492a91b, which is pushed.
- After pushing: add the `open` URLs to the cloud catalog's five web runners (llama-cpp 8080, kiwix 8090, versatiles 8091, whisper-cpp 8092, audio-cpp 8093) once the cloud pin moves to a public commit with the field; deploy the licensing stack (delayed payments, `metadata.product` check, device ids), after the webhook secret is set.
- Run `svalbard host` on a Windows or Linux machine with a discrete GPU as the second M02 reference host.
- Production keys (key id `2026-1`) are in Secrets Manager and Bitwarden; delete the copies left in the macOS login Keychain when ready.
- First real release (10): the Developer ID secrets and `CLOUD_DISPATCH_TOKEN` on this repo, one manual test release on all four platforms, then `Formula/svalbard.rb` in `coderscantina/homebrew-tap`. See [docs/operations/release.md](operations/release.md).
- Drives (10): a fulfillment Pro key for the flashing Mac, `scripts/stripe-products.sh test` then `live` in the cloud repo, the Austrian registration in Stripe Tax. Then flash one real drive with [the runbook](operations/drive-fulfillment.md).
- Stripe webhook endpoint and SES sender for 08; the cloud repo's `docs/STATUS.md` lists the steps.
- 09: dispatch `catalog publish` with `stage=production` after pushing; run each reference profile offline for the `tested_profiles` evidence.
- Release gate (11): the first real release, the Stripe async payment events on the live endpoint, and [the run script](operations/release-gate.md) with a real Pro purchase, a 1 TB drive and both reference hosts.
- Open decision: store a file once per sha256 on the kit (about 17 GB saved on the 1 TB gate kit). It changes the kit layout contract in a way that is not additive, so it needs Mike's call.

## Next

Nothing left that needs no input: the rest is Mike's list above. [12 gpui app](milestones/12-gpui-app.md) waits until 11 passes. Build with `cargo +1.100.0` (see AGENTS.md gotchas), and give each parallel worktree its own `CARGO_TARGET_DIR`: a shared one mixed builds between worktrees on 2026-12-08.
