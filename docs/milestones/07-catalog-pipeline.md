# Milestone 07: Catalog pipeline

## Outcome

In the private cloud repo, a pull request with catalog TOML changes is checked (URLs reachable, sizes and hashes match), and a merge compiles, signs and publishes the free and Pro catalogs to S3 behind CloudFront on a staging stage.

## Dependencies and ownership

Requires 01. Domain registration ([0012](../decisions/0012-domain.md)) before production URLs are pinned. Cloud engineer owns the cloud repo's `crates/catalog-build/`, `catalog/` layout, the catalog part of `infra/` and its CI.

## Work

1. Create `coderscantina/svalbarddb-cloud` with a Cargo workspace depending on `svalbard-schema` by git tag, and a CDK app with staging and production stages in eu-central-1, account per barkeep.
2. `catalog-build check`: validate TOML against the schema, HEAD every URL, and hash new or changed files (cached by URL and size).
3. `catalog-build compile`: produce canonical JSON for free and Pro, including profiles and revoked license hashes read from DynamoDB.
4. Sign in CI with the key from AWS, publish to S3, invalidate CloudFront. The Pro catalog is private and only reachable through signed URLs.
5. Scheduled job that re-checks upstream URLs and opens a pull request marking 404s as `vanished`.

## Acceptance criteria

- A pull request with a wrong sha256 fails the check.
- A merge publishes a catalog that the milestone 01 verifier accepts with the staging public key.
- The Pro catalog is not readable without a signed URL.
- The scheduled job flags a removed fixture URL as `vanished`.

## Evidence and handoff

Report at `evidence/m07-catalog-pipeline.md`. Consumed by 09 and 10.
