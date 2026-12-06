# M01 evidence: contracts and fixtures

Source revision: branch `m01-contracts-fixtures`, schema at `2e4fa2e`, fixtures at `08e27dc`, plus the docs commit that adds this report. Machine: Mac, macOS 27.2.1 arm64. Toolchain: rustc and cargo 1.92.0. Run on 2026-12-06.

## Commands

```sh
cargo fmt --all --check                                   # clean
cargo clippy --workspace --all-targets -- -D warnings     # clean
cargo test --workspace                                    # 31 passed, 0 failed
```

`svalbard-schema`: 20 tests (contracts 6, signing 5, license key 9). `svalbard-fixtures`: 11 tests (catalog 6, server 5). The server tests ran five times in a row without a flake.

## Acceptance criteria

| Criterion | Evidence |
| --- | --- |
| Fixture catalog round-trips TOML to JSON to types and back without loss | `fixtures/server/tests/catalog.rs`: every entry file and `catalog.toml` round-trip; the compiled catalogs re-serialize to exactly their signed bytes. `crates/schema/tests/contracts.rs` does the same for the contract examples. |
| One changed byte in a catalog or token fails verification; one changed character in a license key fails its check | `crates/schema/tests/signing.rs` flips every byte position of a catalog, a token payload and a signature. `fixtures/server/tests/catalog.rs` flips a byte of the real fixture catalog. `crates/schema/tests/license_key.rs` tries all 31 substitutions at all 12 positions and every adjacent swap over 21 keys. |
| Fixture server serves ranges and injected failure modes | `fixtures/server/tests/server.rs`: full GET, `bytes=a-b`, `bytes=a-`, `bytes=-n`, `416`, multi-range as `200`, the faults `NotFound`, `ServerError`, `Slow`, `Truncate`, `Corrupt`, clearing a fault, a fault on a catalog path, the `/_fault` control endpoint, and a catalog served on a random port that verifies and points at that port. |
| Contracts and types agree in both directions | All schema types use `deny_unknown_fields`. `crates/schema/tests/contracts.rs` deserializes the filled-in contract examples in `crates/schema/tests/data/` and compares the re-serialized Value with the source, so a field missing on either side fails. |

The demo commands in `AGENTS.md` were run against the bin on port 8765: catalog fetch, a `206` range with `content-range: bytes 0-99/262144`, `500` after injecting `server_error`, `200` after clearing it, and the committed catalog bytes served unchanged (`cmp`).

## Contract changes (additive, schema version 1)

- Catalog: tool entries use the runner shape (per-platform builds); catalog profiles gain `gpu` (required) and optional `vram_gb`; optional fields are omitted, never `null`; the published catalog file is exactly the signed canonical bytes and is verified before parsing; `.sig` is padded base64.
- Entitlement: license key parsing rules and the GF(32) check symbol; the exact input of `sha256(key)`; `payload` and `sig` encoding; `key_id` must name the key that verified.

Consumers: 02 to 06 use the schema crate and fixture server; 07 and 08 use the schema crate by git tag and the signing helpers.

## Not verified

- Windows and Linux. CI comes with milestone 02. `fixtures/.gitattributes` keeps fixture bytes stable on Windows checkouts, untested there.
- Throughput and capacity fixtures (sparse multi-GB file, generated large catalog) belong to 03 and 04.

## Known gaps

- The catalog-level source file (`catalog.toml`: revision, profiles, revoked list) has no type in `svalbard-schema` and no format in the catalog contract. `CatalogSource` lives in `svalbard-fixtures`. Milestone 07 needs it too, so it should move to the schema crate.
- `revision`, `minimum_client`, ids and hashes are plain strings without format checks. Version comparison for `minimum_client` is a 05 task.
- `svalbard-fixtures build` rewrites entry TOML files, so comments in `fixtures/catalog/<slot>/*.toml` do not survive a build.
