# Changelog

All notable changes to this project are documented in this file. SvalbardDB uses [Calendar Versioning](https://calver.org/) with the format `YYYY.M.D`.

## [Unreleased]

### Added

- `svalbard-schema`: catalog, lock and entitlement types with canonical JSON and Ed25519 signing
- Fixture catalog and a local fixture server for tests
- `svalbard host`: the current machine as a host profile, catalog templates and storage targets
- `svalbard plan --redistributable-only` and the drive fulfillment runbook for prebuilt Pro drives
- Release pipeline: signed and notarized builds for macOS, Windows and Linux on a tag, a Homebrew formula, `svalbard-release` to sign and verify the self-update manifest, and a test release that checks self-update on all four platforms
