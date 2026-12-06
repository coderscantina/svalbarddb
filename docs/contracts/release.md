# Release manifest contract

`svalbard update` replaces the `svalbard` builds on the drive and on the host from a signed release manifest ([0006](../decisions/0006-self-contained-drive.md)). Milestone 10 publishes it with every release. `ReleaseManifest` in `svalbard-schema` reads it.

## Manifest

Published as `release.json` with a detached `release.json.sig` in the release bucket, at `https://releases.svalbarddb.com/release.json` for the latest release.

```json
{
  "schema": 1,
  "version": "2026.12.1",
  "released_at": "2026-12-20T09:00:00Z",
  "builds": [
    { "platform": "macos-arm64", "url": "https://releases.svalbarddb.com/2026.12.1/macos-arm64/svalbard", "size": 18400000, "sha256": "<hex>" },
    { "platform": "windows-x64", "url": "https://releases.svalbarddb.com/2026.12.1/windows-x64/svalbard.exe", "size": 19100000, "sha256": "<hex>" },
    { "platform": "linux-x64", "url": "https://releases.svalbarddb.com/2026.12.1/linux-x64/svalbard", "size": 18900000, "sha256": "<hex>" },
    { "platform": "linux-arm64", "url": "https://releases.svalbarddb.com/2026.12.1/linux-arm64/svalbard", "size": 18200000, "sha256": "<hex>" }
  ]
}
```

- `version` is the calver of the release, `YYYY.M.N` like the workspace version and `minimum_client`. Versions compare as three numbers.
- `builds` holds one entry per platform. Each `url` serves the bare executable, not an archive, so the hash covers exactly the file that lands in `bin/<platform>/`.
- `sha256` is lowercase hex. `size` is in bytes.
- Readers ignore unknown fields. Old builds read this file to update themselves, so later releases may add fields but never rename or remove one.

## Signing

Canonical JSON (sorted keys, no whitespace) signed with Ed25519, the same key pair and `.sig` format as the [catalog](catalog.md#signing). `svalbard` verifies the bytes against its built-in keys before parsing them.

## Applying a release

- A build is replaced only after its download matches `size` and `sha256`.
- The replaced build stays next to the new one as `svalbard.previous` (`svalbard.previous.exe` on Windows) until the next update. When the platform is the running one, the new build must answer `--version` with `svalbard <version>` before the update counts; otherwise the previous build is moved back.
- A tampered manifest, signature or binary changes nothing.
