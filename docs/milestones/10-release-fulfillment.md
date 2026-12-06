# Milestone 10: Release pipeline and drive fulfillment

## Outcome

A tag produces signed builds of `svalbard` for all four platforms, a Homebrew formula and a signed self-update manifest in the release bucket. A written runbook lets Mike flash, verify and ship a 199 EUR 1 TB drive with a Pro key.

## Dependencies and ownership

Requires 05, 07 and 08. Release owner owns `scripts/release.sh`, `.github/workflows/release.yml`, `docs/operations/drive-fulfillment.md`, and the Stripe drive product setup in the cloud repo.

## Work

1. Copy gh0st's calver `release.sh` and release workflow, add Windows and Linux targets, macOS signing and notarization with the existing Coder's Cantina secrets.
2. Publish binaries and the signed release manifest to the release bucket behind CloudFront, plus GitHub releases and the Homebrew tap.
3. Stripe products for Pro and the drive. Drive orders issue a Pro key for the shipment.
4. Write the fulfillment runbook: which SSD, which template profiles, `svalbard sync`, `svalbard verify` offline, only `redistributable` entries ([0004](../decisions/0004-no-mirror.md)), key card, packaging.

## Acceptance criteria

- A test tag produces signed builds that install and self-update from the previous test build on all four platforms.
- A drive flashed by following the runbook passes `svalbard verify` offline.
- The release fails early when a signing secret is missing.

## Evidence and handoff

Report at `evidence/m10-release-fulfillment.md`. Consumed by 11.
