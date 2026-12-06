# 0009: AWS serverless licensing with signed offline entitlements

Status: Adopted by Mike on 2026-12-06. Amended by Mike on 2026-12-06: region eu-west-1, like the rest of the coderscantina account, and an offline backup of the production keys in Bitwarden.

## Problem
Pro needs licensing that is much better than RAVN's activate and never needs our server once activated.

## Constraints
RAVN's activate returns unsigned JSON trusted for 24h, binds one key to one device, has no tests, a non timing-safe webhook check and no stages.

## Choice
CloudFront, Rust Lambdas built with cargo-lambda, DynamoDB, Stripe as merchant of record, CDK with separate stages, region eu-west-1. Readable keys, Ed25519-signed entitlements verified offline forever, 5 devices per key with self-serve deactivate, revocations in the signed catalog, idempotent timing-safe webhooks, tests against DynamoDB Local.

## Rejected alternatives
- Laravel service, Rust axum server, merchant-of-record keys only, fully static decryption keys, RAVN's design cleaned up.

## Consequences
Signing keys live in AWS and CI secrets, with one offline backup in Mike's Bitwarden. The AWS account comes from barkeep.

## Affected contracts
[Entitlement](../contracts/entitlement.md).
