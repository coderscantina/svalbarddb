# Milestone 01: Contracts and fixtures

## Outcome

The catalog, lock file and entitlement formats exist as Rust types with signing and verification, and agents have a local fixture catalog with tiny fake files served over HTTP. Every later milestone builds and tests against these without touching the internet.

## Dependencies and ownership

Requires nothing. Contract owner owns `Cargo.toml` (minimal workspace), `crates/schema/`, `fixtures/` and `docs/contracts/`.

## Work

1. Create a minimal Cargo workspace with `crates/schema` only. Milestone 02 adds the rest.
2. Implement the [catalog](../contracts/catalog.md), [kit layout](../contracts/kit-layout.md) lock and profile, and [entitlement](../contracts/entitlement.md) types with serde, canonical JSON serialization, Ed25519 sign and verify, and the license key format with its check symbol.
3. Write a fixture catalog in TOML and its compiled, signed JSON: every slot, at least two variants per model entry, runners for all four platforms, one `deprecated` and one `vanished` entry, two profile templates, one revoked license hash. Files are tiny generated blobs with real sha256 values.
4. Add a test signing key pair (marked test-only) and a local fixture HTTP server that serves the catalog and files, supports range requests, and can inject a slow, broken or 404 response on demand.
5. Fill the AGENTS.md demo section with how to start the fixture server.

## Acceptance criteria

- The fixture catalog round-trips TOML to JSON to types and back without loss.
- A catalog or token with one changed byte fails verification. A license key with one changed character fails its check.
- The fixture server serves ranges and the injected failure modes, shown by tests.
- Contracts and types agree: every field in the contracts exists in the schema crate and the reverse.

## Evidence and handoff

Report at `evidence/m01-contracts-fixtures.md`. Consumed by 02 to 08.
