# Milestone 04: Sync engine

## Outcome

`svalbard sync` turns a plan into a kit on a drive: parallel resumable downloads with streaming sha256, runners placed per platform, LICENSES written, `svalbard` copied for every platform, and the lock file updated after each file. `svalbard verify` checks a kit fully offline.

## Dependencies and ownership

Requires 01 and 02. Client engineer owns `crates/core/src/sync/`, `crates/core/src/verify/` and the `sync` and `verify` subcommands.

## Work

1. Download into `.svalbard/partial/` with HTTP range resume, hash while streaming, and move into place only on a matching sha256.
2. Run downloads in parallel with a bounded pool and per-host limits, and show progress and throughput.
3. Write the lock atomically after each completed file, per the [kit layout contract](../contracts/kit-layout.md).
4. Place runners under `runners/<platform>/`, extract archives where the catalog says so, and write `LICENSES/` and `README.txt`.
5. Copy `svalbard` builds for every platform in the kit to `bin/`. Until milestone 10 publishes builds, the current binary is copied and missing platforms are reported.
6. `svalbard verify` rehashes every file in the lock and reports missing, corrupt and extra files without network access.

## Acceptance criteria

- Killing a sync mid-file and restarting resumes from the partial file and finishes with all hashes matching.
- A corrupted fixture file fails, is retried, and never replaces a good file.
- A 404 for one file fails that file and leaves the rest of the kit complete and valid.
- Downloads from a local server saturate a 1 Gbit link (measured with a throttled local server).
- `svalbard verify` passes with networking disabled.

## Evidence and handoff

Report at `evidence/m04-sync-engine.md` with throughput and resume runs. Consumed by 05, 06 and 10.
