# Release process

A release ships the bare `svalbard` executable for `macos-arm64`, `windows-x64`, `linux-x64` and `linux-arm64`, a Homebrew formula, and the signed self-update manifest ([release contract](../contracts/release.md)). The version is calver, `YYYY.M.D` without zero padding, and the tag is `v<version>`.

## Cut a release

1. Make sure `main` is green and the Unreleased section of [CHANGELOG.md](../../CHANGELOG.md) describes the release.
2. From a clean `main` that matches `origin/main`, on a Mac, run:

   ```bash
   scripts/release.sh
   ```

   It sets the workspace version in the root `Cargo.toml` to today's date, refreshes `Cargo.lock`, moves the Unreleased notes under the new version, commits `🔖 release v<version>`, tags `v<version>` and asks before it pushes `main` and the tag. `-y` skips the question. It stops when the tag exists, so a second release on one day needs a version set by hand.

3. The tag starts the [Release workflow](../../.github/workflows/release.yml). See [what a tag build does](#what-a-tag-build-does).
4. Copy `svalbard.rb` from the GitHub release to `Formula/svalbard.rb` in `coderscantina/homebrew-tap` and push, as for gh0st. Then check:

   ```bash
   brew update
   brew install coderscantina/tap/svalbard
   svalbard --version
   ```

## What a tag build does

1. **Preflight** (ubuntu): `scripts/release-preflight.sh` fails with one line naming every missing secret below, before any build starts. Then the tag must match the workspace version.
2. **Build** (one runner per platform, as in CI): `scripts/release-build.sh <platform>` builds `svalbard-cli` with `--release --locked`. Linux builds link musl statically so the drive's binary runs on old distros. The Windows build links the C runtime statically, so a bare Windows machine needs no VC++ runtime. On macOS the workflow imports the certificate into a temporary keychain, and the script signs with the hardened runtime and a timestamp and notarizes a zip of the binary. A bare executable cannot hold a stapled ticket, so Gatekeeper checks the notarization online the first time a downloaded copy runs. `REQUIRE_SIGNING=1` makes a missing identity fail instead of signing ad hoc.
3. **Publish** (ubuntu): renames the builds to the flat assets `svalbard-macos-arm64`, `svalbard-linux-x64`, `svalbard-linux-arm64` and `svalbard-windows-x64.exe`, writes `checksums.txt`, renders `svalbard.rb` with `scripts/render-homebrew.sh`, creates the GitHub release and uploads all of them. Then it starts `release-publish.yml` in `coderscantina/svalbarddb-cloud` with the version and `stage=production`.

The cloud repo's `release-publish` workflow takes the builds from the GitHub release, signs `release.json` with the production key using `svalbard-release sign`, checks it with `svalbard-release verify`, and uploads the builds and the manifest to the release bucket: `https://releases.svalbarddb.com/<version>/<platform>/<file>` and `https://releases.svalbarddb.com/release.json` with `release.json.sig`. The production signing key never reaches this repo.

## Secrets

Repository secrets of `coderscantina/svalbarddb`. The Apple ones are the Coder's Cantina secrets gh0st uses.

| Secret | What and where from |
| --- | --- |
| `APPLE_CERTIFICATE_P12` | The "Developer ID Application" certificate with its private key, exported from Keychain Access as `.p12` and base64 encoded (`base64 -i cert.p12`) |
| `APPLE_CERTIFICATE_PASSWORD` | The password set when exporting that `.p12` |
| `APPLE_SIGN_IDENTITY` | The identity name, like `Developer ID Application: Name (TEAMID)`. `security find-identity -v -p codesigning` lists it |
| `APPLE_ID` | The Apple account that notarizes |
| `APPLE_TEAM_ID` | The team id from the Apple Developer membership page |
| `APPLE_APP_PASSWORD` | An app-specific password for that account, from account.apple.com |
| `CLOUD_DISPATCH_TOKEN` | A fine-grained GitHub token with Actions read and write on `coderscantina/svalbarddb-cloud`, to start `release-publish` |

## Test release

Run the Release workflow by hand (`gh workflow run release.yml --ref <branch>`). It needs no secrets and publishes nothing. On each of the four runners it:

1. builds with `scripts/release-build.sh <platform> --test-key`, which enables the `test-key` cargo feature: the release build also trusts the fixture test key in `fixtures/keys/`. A tag build refuses `--test-key`.
2. runs `scripts/release-selftest.sh <platform>`: it builds the same commit at version `2000.1.1` as the previous build, serves `fixtures/` on port 8765, has the previous build plan and sync a small free kit, signs a release of the new build with the fixture test key and serves it on port 8766, and runs the previous build's `svalbard update`. The kit's build and the host copy must then answer the new version, with `svalbard.previous` kept.
3. uploads the build as the workflow artifact `svalbard-test-<platform>-<commit>`.

macOS test builds are signed ad hoc, so Gatekeeper blocks them on other Macs until `xattr -d com.apple.quarantine svalbard`.

The selftest runs locally too, for example on a Mac:

```bash
scripts/release-build.sh macos-arm64 --test-key
scripts/release-selftest.sh macos-arm64
```

## Sign and verify by hand

`svalbard-release` (crate `crates/release`) writes and checks the manifest for a directory that holds `<platform>/svalbard` (`svalbard.exe` for `windows-x64`):

```bash
RELEASE_SIGNING_KEY="$(cat fixtures/keys/test-signing.key)" \
  cargo run -p svalbard-release -- sign --dir dist --version 2026.12.6 \
  --base-url https://releases.svalbarddb.com --all-platforms
cargo run -p svalbard-release -- verify --dir dist --public-key fixtures/keys/test-signing.pub
```

`sign` writes `release.json` and `release.json.sig` into the directory. `RELEASE_SIGNING_KEY` is the base64 32-byte seed. `verify` checks the signature, each build's size and sha256, and that each url ends in `/<version>/<platform>/<file>`.

## Rollback

A bad release is replaced, not edited. Delete the GitHub release and tag, fix the problem and release again. If the tap already points at the bad files, push the previous tap commit. `svalbard update` only installs a newer version, so a fixed release needs a new version.

## Troubleshooting

- **Preflight fails on the secrets.** The error lists the missing ones. Add them in the repository settings and rerun the workflow.
- **Preflight fails on the version.** The tag does not match `version` in `Cargo.toml`. Use `scripts/release.sh`.
- **Notarization fails.** `xcrun notarytool log <submission id> --keychain-profile <profile>` lists what Apple rejected.
