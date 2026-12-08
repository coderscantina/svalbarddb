# Fixtures

A local stand-in for the catalog, its files and the licensing data, so tests and demos never touch the internet. Everything here is fake and test-only.

## What is here

- `catalog/catalog.toml`: catalog-level fields (revision, profiles, revoked license hashes).
- `catalog/<slot>/<id>.toml`: one source file per entry, in the [catalog contract](../docs/contracts/catalog.md) format. Every slot has an entry; model entries have two or three variants, strongest first.
- `catalog/dist/catalog-free.json` and `catalog-pro.json` with their `.sig` files: the compiled catalogs, signed with the test key.
- `files/`: one generated blob per file ref, served at `/files/<slot>/<id>/<variant>[/<platform>]/<path>`. Its bytes depend only on its path and size. The largest is the 256 KiB `wikipedia-en` nopic ZIM, for range and slow-transfer tests.
- `keys/`: the test signing key pair, key id `test-1`.
- `server/`: the `svalbard-fixtures` crate, which builds the catalogs and serves this directory.

## Rebuild

Edit the TOML sources, setting `path` and `size` of each file, then run:

```sh
cargo run -p svalbard-fixtures -- build
```

It regenerates the blobs, fills in each file's `url` and `sha256`, rewrites the entry sources and signs both catalogs. A test fails when the committed files differ from a fresh build, so never edit `files/` or `catalog/dist/` by hand.

## Test license keys

| Key | State |
| --- | --- |
| `SVAL-VA1D-TEST-0007` | valid, not revoked |
| `SVAL-REV0-KEDT-ESTP` | valid format, its hash is in `revoked_licenses` |

Both are also exported as `VALID_TEST_KEY` and `REVOKED_TEST_KEY`.

## Server

`FixtureServer::start()` serves this directory on a free 127.0.0.1 port until dropped. Because its port is not 8765, it rewrites the catalogs' file URLs to its own `base_url()` and signs them again with the test key. `serve --port 8765` serves the committed catalogs unchanged.

| Route | Serves |
| --- | --- |
| `GET /catalog-free.json`, `/catalog-pro.json` and `.sig` | the signed catalogs |
| `GET /files/<path>` | a blob |
| `POST /_fault` | sets or clears a fault, body `{"path": "/files/...", "fault": {"kind": "slow", "bytes_per_sec": 1024}}`, `"fault": null` clears |

GET supports one range per request (`bytes=a-b`, `bytes=a-`, `bytes=-n`) with `206` and `Content-Range`, and answers `416` when the range starts past the end. A multi-range request gets `200` with the full body.

Faults apply to one path, file or catalog, until cleared:

| Fault | JSON `kind` | Effect |
| --- | --- | --- |
| `NotFound` | `not_found` | `404` |
| `ServerError` | `server_error` | `500` |
| `Slow { bytes_per_sec }` | `slow` | full headers, body paced at that rate |
| `Truncate { after_bytes }` | `truncate` | full headers, connection closes after that many body bytes |
| `Corrupt` | `corrupt` | same length, one byte flipped, so sha256 fails |

The server also fakes the licensing API under `/v1` (`server.api_url()` from tests), following the [entitlement contract](../docs/contracts/entitlement.md). It keeps activations in memory and signs tokens with the test key.

| Route | Answers |
| --- | --- |
| `POST /v1/activate` `{key, device_id, device_label}` | `201` token for `SVAL-VA1D-TEST-0007`, `409 device_limit` with `active_devices` and `devices` on a sixth device, `403 license_revoked` for `SVAL-REV0-KEDT-ESTP`, `404 unknown_key` for any other key |
| `POST /v1/deactivate` `{key, device_id}` | `204` for any device of the key, also one that is not active |
| `POST /v1/catalog-url` `{token: {payload, sig}}` | `200 {url, sig_url, expires_at}` pointing at this server's `/catalog-pro.json` and its `.sig` with a fake CloudFront query (ignored), `401 invalid_token` for a token that does not verify with the test key, `403 license_revoked` for a token of `SVAL-REV0-KEDT-ESTP` |

```sh
SVALBARD_CONFIG_DIR=/tmp/svalbard-demo cargo run -p svalbard-cli -- activate SVAL-VA1D-TEST-0007 --api http://127.0.0.1:8765/v1
```

From tests: `server.inject(path, fault)`, `server.clear(path)`, `server.hits(path)` (GET requests seen) and `server.publish(path, bytes)`, which serves a body the test made, such as a newer signed catalog or a release manifest, in place of anything at that path. `path` is a URL path such as `/catalog-free.json` or a full URL on the server.
