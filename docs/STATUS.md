# Status

Updated 2026-12-06. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record, holds the kickoff doc set (56a17a8).
- `m01-contracts-fixtures`: milestone 01 complete. `svalbard-schema`, the fixture catalog and the fixture server, with fmt, clippy and 31 tests passing. Waiting on Mike's go to merge into `main`. Lives in the T3 worktree `~/.t3/worktrees/svalbarddb/m01-contracts-fixtures-*`.

## Uncommitted work

None.

## Running

None.

## Waiting on Mike

- Merge `m01-contracts-fixtures` into `main`. Recommend merging; it unblocks 02, 07 and 08.
- Register svalbarddb.com ([0012](decisions/0012-domain.md)) before milestones 07 and 08 deploy.
- Open product decisions: none in the [milestone index](milestones/README.md#open-decisions).

## Next

After the merge, wave 2 runs as three T3 threads, each in its own worktree from local `main`:

1. [Milestone 02](milestones/02-workspace-host-detection.md): workspace scaffold and host detection, this repo.
2. [Milestone 07](milestones/07-catalog-pipeline.md): catalog pipeline, in the new local repo `~/Development/products/svalbarddb-cloud`.
3. [Milestone 08](milestones/08-licensing-service.md): licensing service, same cloud repo.
