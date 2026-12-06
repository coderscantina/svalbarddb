# Milestone 03: Planner

## Outcome

Given a catalog, host profiles, a storage target and a slot selection, `svalbard plan` shows which variant each profile gets per slot, the total size including runners and binaries per platform, and what does not fit and why.

## Dependencies and ownership

Requires 01 and 02. Client engineer owns `crates/core/src/plan/` and the `plan` subcommand in `crates/cli/`.

## Work

1. Implement the fit rule from the [catalog contract](../contracts/catalog.md#fit-rule) as a pure function.
2. Pick the best fitting variant per slot and profile, deduplicate files across profiles, and add runners and `svalbard` builds for every platform in the kit.
3. Respect the storage reserve and report the shortfall with suggestions: a smaller variant, dropping a slot, or a bigger drive.
4. Hide `deprecated` and `vanished` entries from new plans, and Pro entries without a valid entitlement.
5. Output a human table and `--json`, which writes the planned `selection` and `files` in lock format.

## Acceptance criteria

- A kit for two fixture profiles with different memory classes picks different chat variants and lists shared files once.
- A selection that exceeds the drive explains which item does not fit and by how much.
- Planning the generated large catalog with three profiles takes under 200 ms on a reference host.

## Evidence and handoff

Report at `evidence/m03-planner.md` with the timing. Consumed by 05 and 06.
