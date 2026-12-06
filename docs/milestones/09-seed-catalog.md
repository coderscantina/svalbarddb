# Milestone 09: Seed catalog and tested profiles

## Outcome

The production catalog holds the v1 picks from the [seed catalog](../contracts/catalog-seed.md) with pinned files, hashes, licenses, runners for every platform and free or Pro tiers, and the two reference profiles are tested with evidence.

## Dependencies and ownership

Requires 07. The picks and the free vs Pro split are settled in the [seed catalog](../contracts/catalog-seed.md) and [0013](../decisions/0013-free-vs-pro.md). Curator owns the cloud repo's `catalog/` entries and evidence notes.

## Work

1. Write one TOML entry per pick, pinned to exact commits and release assets, with every companion file (vision projectors, configs, license files).
2. Add runner entries for each pick's runners on all four platforms, pinned to versions that worked offline.
3. Set `license`, `redistributable` and `tier` per entry.
4. On each reference host, sync a kit, go offline, launch each slot's runner with its model, and write an evidence note per tested profile.

## Acceptance criteria

- `catalog-build check` passes on the full seed.
- Every slot has at least one entry that fits each reference profile, or the seed catalog records why the slot is empty for it.
- Each `tested_profiles` value has an evidence note.

## Evidence and handoff

Report at `evidence/m09-seed-catalog.md`. Consumed by 10 and 11.
