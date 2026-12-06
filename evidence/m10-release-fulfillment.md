# M10 evidence: release pipeline and drive fulfillment

Source revision: public repo branch `m10-release-fulfillment` (task A release pipeline `a382a8e`, `a99b8fb`, `1fb98ae`; task B drive runbook `6fe3ab8`, `141e301`; merged with `main` after 06 at `2ca82cb`), plus the docs commit that adds this report. Cloud repo branch `m10-release-fulfillment` (`1121acc` to `d3c4f6e`). Machine: MacBookPro18,1 (M1 Pro, 32 GB), macOS 27.2.1 arm64. Toolchain: rustc and cargo 1.100.0. Run on 2026-12-06 and 2026-12-07.

## What a release does

1. `scripts/release.sh` (from gh0st) bumps the workspace version to `YYYY.M.D`, moves the changelog's Unreleased section, commits, tags `v<version>` and asks before pushing.
2. The tag starts `.github/workflows/release.yml`:
   - `preflight` fails the run before any build when one of `APPLE_CERTIFICATE_P12`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGN_IDENTITY`, `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`, `CLOUD_DISPATCH_TOKEN` is missing, or the tag does not match the workspace version.
   - `build` builds bare executables for `macos-arm64` (signed with hardened runtime, notarized), `windows-x64` (static CRT), `linux-x64` and `linux-arm64` (static musl).
   - `publish` uploads them to the GitHub release as `svalbard-<platform>[.exe]` with `checksums.txt` and the rendered Homebrew formula, then dispatches `release-publish.yml` in the cloud repo.
3. The cloud repo's `release-publish` workflow downloads the assets, checks them against `checksums.txt`, signs `release.json` with the catalog key from Secrets Manager (`svalbard-release sign --all-platforms`), verifies it against `catalog/keys/<stage>.pub`, uploads the builds to `s3://<release bucket>/<version>/<platform>/`, then `release.json` and `.sig`, and invalidates `/release.json*`. The signing key never leaves the cloud repo's CI and AWS, as the technical briefing requires.
4. A manual run of the release workflow is a test release: builds with the `test-key` feature (they trust the fixture key), and on each platform `scripts/release-selftest.sh` has a `2000.1.1` build of the same commit update itself to the new build. Nothing is published, and `release-build.sh` refuses `--test-key` on a tag.

## Commands

```sh
cargo +1.100.0 fmt --all --check                                         # clean
cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings  # clean
cargo +1.100.0 test --workspace --locked                                 # 103 passed, 1 ignored (M04 throughput)
shellcheck scripts/*.sh && actionlint .github/workflows/release.yml      # clean
RUSTUP_TOOLCHAIN=1.100.0 scripts/release-build.sh macos-arm64 --test-key && scripts/release-selftest.sh macos-arm64
```

Cloud repo, in `infra/`: `bun run typecheck`, `bun run test` (19 pass), `bun run synth`; `shellcheck scripts/*.sh`, `actionlint .github/workflows/*.yml` clean. `release-publish.sh` ran with stub `aws` and `svalbard-release` executables; `license-key.sh` ran against DynamoDB Local.

New tests:

- `crates/release/tests/release.rs` (4): sign then verify round-trips with the fixture key; a changed binary fails verify; a manifest signed with another key fails; `--all-platforms` fails when a platform is missing.
- `crates/cli/tests/plan_redistributable.rs` (2): `plan --redistributable-only` refuses `minimax-music-3-small` and names it; `qwen3.8-4b` passes.
- Cloud `infra/test/release-stack.test.ts` and one catalog domain test: role trust per stage, publish role actions, private bucket, SSM parameters, custom domain alias.

## Acceptance criteria

| Criterion | Result | Evidence |
| --- | --- | --- |
| A test tag produces signed builds that install and self-update from the previous test build on all four platforms | Pass on macOS arm64 only; the other three platforms and real signing have not run | `release-selftest.sh macos-arm64` on the integrated branch: `PASS: svalbard 2000.1.1 updated itself to 2026.12.0 on macos-arm64`, kit and host copies answer `svalbard 2026.12.0`, both `svalbard.previous` answer `svalbard 2000.1.1`. The same test runs on Windows and Linux runners in the workflow's test release, which needs the repo pushed. Signing and notarization need Mike's Developer ID secrets. |
| A drive flashed by following the runbook passes `svalbard verify` offline | Pass, against the fixture server | `docs/operations/drive-fulfillment.md` followed on a 1 GB exFAT disk image named `SVALBARD`: activate the fulfillment key, plan two templates with `--redistributable-only`, copy the Pro catalog into `.svalbard/`, `sync --plan`, `update`. With the fixture server stopped (`curl` refused), `svalbard verify --kit /Volumes/SVALBARD` printed `47 files ok (333.5 kB), 0 missing, 0 corrupt, 0 pending, 0 extra`. A planned non-redistributable entry exits 1 and is named. A second run with a four-platform test release signed by the fixture key showed `svalbard update` filling `bin/` for all four platforms (`3 updated, 2 current, 0 failed`), and `verify` was clean afterwards. |
| The release fails early when a signing secret is missing | Pass locally | `scripts/release-preflight.sh` with an empty env exits 1 and lists all seven names; with only `CLOUD_DISPATCH_TOKEN` missing it exits 1 naming it; with all set it passes. In the workflow, `build` needs `preflight` on tags, so no build starts. |

## URLs

Confirmed, no code change: `https://releases.svalbarddb.com/release.json` (builds at `/<version>/<platform>/<file>`) and `https://catalog.svalbarddb.com/catalog-free.json`. The cloud repo's release stack and catalog stack take these as custom domains in production from CDK context (`releaseCertificateArn`, `catalogCertificateArn`). Pro catalog signed URLs keep working on the custom domain, since CloudFront checks the policy against the requested URL and the key group sits on the `pro/*` behaviour.

## Stripe

The cloud repo's `scripts/stripe-products.sh <test|live>` creates "SvalbardDB Pro" (19.90 EUR, lookup key `svalbarddb_pro`) and "SvalbardDB drive, 1 TB" (199 EUR, `svalbarddb_drive_1tb`, collects shipping address and phone) with payment links and `metadata[product]`. Every paid checkout already issues a Pro key by email, so a drive order issues one too. `scripts/license-key.sh <stage> <checkout session id>` prints it for the key card. The Stripe CLI is not installed here; the script ran against a stub only.

## Interface and contract changes

- New crate `svalbard-release` (`sign`, `verify`), consumed by the cloud repo's `release-publish` workflow.
- `svalbard-core` and `svalbard-cli` feature `test-key`: release builds that also trust the fixture key, for test releases only. `fixtures/keys/README.md` records the exception.
- `svalbard plan --redistributable-only`.
- No contract change. `docs/contracts/release.md` is published as written.

## Not verified

- Windows and Linux builds, their musl and static CRT linking, and the selftest under Git Bash: no runners here, nothing pushed.
- Developer ID signing and notarization: no certificate here, only the ad hoc path ran.
- The workflows have never run: job conditions, artifact names, `gh release`, the cross-repo dispatch and the AWS steps are linted and stub-tested only.
- `stripe-products.sh` against the real Stripe CLI and API. Whether payment link metadata reaches the checkout session is unconfirmed.
- A real 1 TB drive with the seed catalog: the demo used fixture entries on a 1 GB image.
- `START.html`: the runbook asks to check for it, but no command writes it yet.
