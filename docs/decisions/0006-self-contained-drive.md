# 0006: The drive is self-contained and updates itself

Status: Adopted by Mike on 2026-12-06

## Problem
"Self update" has to cover both the kit content and `svalbard`, and must work from any machine.

## Constraints
The machine that built the kit may be gone. Offline use must never depend on the host.

## Choice
`svalbard` copies its builds for every platform in the kit to `bin/<platform>/` and writes `svalbard.lock.json`. On any machine, `svalbard update` fetches the signed catalog, diffs against the lock, downloads only changed files with resume and sha256 checks, then updates the binaries on the drive and on the host from a signed release manifest.

## Rejected alternatives
- Kit-only updates with the binary from a package manager.
- Host-installed binary with only the manifest on the drive.

## Consequences
Each release publishes builds for all four platforms and a signed manifest. Self-update keeps the previous binary until the new one runs.

## Affected contracts
[Kit layout](../contracts/kit-layout.md), [catalog](../contracts/catalog.md) `minimum_client`.
