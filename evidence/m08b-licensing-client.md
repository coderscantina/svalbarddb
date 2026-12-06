# M08b evidence: licensing client

Work item 4 of [milestone 08](../docs/milestones/08-licensing-service.md): activate, deactivate, store the token in the OS config dir and on the kit, verify offline. The cloud side runs as 08 in `svalbarddb-cloud`; this client runs against a fake API in the fixture server that follows the same contract and the cloud repo's `docs/licensing.md` (status codes, `active_devices` on `409`).

Source revision: branch `m08b-licensing-client` from `main` at `b55aa71`, plus the commit that adds this report. Machine: MacBookPro18,1 (M1 Pro, 32 GB), macOS 27.2.1 arm64. Toolchain: rustc and cargo 1.100.0. Run on 2026-12-06.

## What was added

- `svalbard-core::license`: `activate`, `deactivate`, `access` (Free, Pro or Revoked, offline, with an injectable `now`), `load_entitlement`, `config_dir`, `kit_token_path`, and `Api`, a blocking reqwest client for `POST /activate` and `/deactivate` (default `https://api.svalbarddb.com/v1`).
- `svalbard-core::trust::key_ring()`: built-in public keys. Empty in release builds until the production key exists; debug builds trust the fixture key `test-1`. M04 adds the same function for catalogs; one ring serves both.
- `svalbard activate <KEY> [--label] [--kit DIR] [--api URL]` and `svalbard deactivate [--key] [--kit DIR] [--api URL]`.
- Fixture server: fake licensing API at `/v1`, in memory, 5-device limit, tokens signed with the test key (`fixtures/server/src/licensing.rs`, `FixtureServer::api_url`, `DEVICE_LIMIT`).

Files in the config dir (`SVALBARD_CONFIG_DIR`, else `~/Library/Application Support/svalbard`, `%APPDATA%\svalbard` or `$XDG_CONFIG_HOME/svalbard`): `license.json` (device id, activated key) and `entitlement.json` (token). The kit copy is `<kit>/.svalbard/entitlement.json`. Files are written through a temp file and rename, mode 0600 on Unix. A token is stored only after it verifies against the key ring and names the requested key and this device.

## Commands

```sh
cargo +1.100.0 fmt --all --check                                  # clean
cargo +1.100.0 clippy --workspace --all-targets -- -D warnings    # clean
cargo +1.100.0 test --workspace                                   # 56 passed, 0 failed
```

New tests: `crates/core/tests/license.rs` (7), `crates/cli/tests/license.rs` (1), unit tests for device ids and the fake API's UUID parsing.

## Acceptance criteria, client side

| Criterion | Evidence |
| --- | --- |
| Activate, sixth-device refusal, deactivate | `a_sixth_device_is_refused_until_one_deactivates`: five devices activate, re-activating one takes no slot, the sixth gets `DeviceLimit` with the five labels, a deactivation frees a slot for it |
| Token verifies with networking disabled | `activation_stores_a_token_that_verifies_offline` stops the server, then `access` returns Pro from the config dir and from the kit alone |
| A token with one changed byte fails | `a_token_with_one_changed_byte_fails`: one payload byte flipped gives `BadSignature` |
| Refunded key drops Pro access | `a_revoked_license_drops_pro_access`: a token for `SVAL-REV0-KEDT-ESTP` is Pro without a catalog and Revoked with the fixture catalog, whose `revoked_licenses` holds its hash |
| Untrusted signer | `a_token_from_an_untrusted_key_is_not_stored` |

CLI run against `svalbard-fixtures serve --port 8766`:

```
$ svalbard activate sval-va1d-test-0007 --label "Home Mac" --kit kit --api http://127.0.0.1:8766/v1
Activated Pro on Home Mac.
Entitlement saved in .../cfg
            and at .../kit/.svalbard/entitlement.json
$ svalbard activate SVAL-REV0-KEDT-ESTP --api ...
Error: This license has been revoked. (license_revoked, HTTP 403)
$ svalbard activate SVAL-VA1D-TEST-0008 --api ...
Error: check the license key for typos
Caused by: invalid license key: check symbol does not match
$ svalbard activate SVAL-VA1D-TEST-0007 --label "Box 5" --api ...   # sixth device
Error: SVAL-VA1D-TEST-0007 is active on 5 devices: Home Mac, Box 1, Box 2, Box 3, Box 4.
Run `svalbard deactivate` on one of them, then activate again.
$ svalbard deactivate --kit kit --api ...
Deactivated this device. Its slot is free for another one.
```

## Not verified

- A token from the staging API: nothing is deployed, and no staging key exists. The cloud 08 thread owns that criterion.
- Windows and Linux config dir paths: only macOS was run.
- Release builds hold no trusted key, so `svalbard activate` in a release build refuses every token until Mike supplies the production public key (`key_id` `2026-1`).
