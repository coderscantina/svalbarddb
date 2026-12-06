# 0003: Hosted signed static catalog, curated as TOML in git

Status: Adopted by Mike on 2026-12-06

## Problem
Where `svalbard` learns which models exist, what they need, where to fetch them and how to check them.

## Constraints
Curation is the paid value. Must verify offline. No server logic needed for reading.

## Choice
One TOML file per entry in the private cloud repo. CI checks every URL and hash, compiles to canonical JSON, signs it with Ed25519, and publishes free and Pro catalogs to S3 behind CloudFront. `svalbard` verifies with public keys built into the binary.

## Rejected alternatives
- Catalog baked into the binary: model updates would need binary releases.
- Live Hugging Face search: no curation, breaks when repos vanish.
- Admin UI: needs a full server app.

## Consequences
Curators work through pull requests. Tested profiles need evidence notes. Revocations ride in the catalog ([0009](0009-aws-signed-entitlements.md)).

## Affected contracts
[Catalog](../contracts/catalog.md).
