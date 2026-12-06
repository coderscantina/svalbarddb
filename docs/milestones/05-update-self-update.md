# Milestone 05: Update and self-update

## Outcome

`svalbard update`, run from any machine against a kit, fetches the signed catalog, shows what changes, downloads only the difference, keeps vanished models, and updates `svalbard` on the drive and on the host from a signed release manifest.

## Dependencies and ownership

Requires 03 and 04. Client engineer owns `crates/core/src/update/` and the `update` subcommand. The release manifest format is added to `crates/schema/` through the contract owner.

## Work

1. Re-resolve the lock's `selection` against the new catalog and diff against `files`: added, changed, kept (vanished or deprecated), unchanged.
2. Show the diff and its size, then apply it with the sync engine. Never delete a `present` or `kept` file. Add an explicit `svalbard prune` for that.
3. Apply `revoked_licenses` and `minimum_client` from the catalog.
4. Define and verify a signed release manifest (version, per-platform URL, size, sha256). Replace the host binary and the drive's `bin/` builds, keeping the previous binary until the new one runs.
5. Work with the drive's copied entitlement on a machine that never activated.

## Acceptance criteria

- Updating an unchanged fixture kit finishes in under 5 s.
- Changing one fixture file's version downloads only that file.
- A `vanished` entry stays on the kit and is reported as kept.
- A tampered release manifest or binary is refused and the old binary keeps working.
- `minimum_client` above the running version triggers self-update before the catalog applies.

## Evidence and handoff

Report at `evidence/m05-update-self-update.md`. Consumed by 06, 10 and 11.
