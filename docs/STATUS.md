# Status

Updated 2026-12-06. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestone 01 merged (schema crate, fixture catalog, fixture server; fmt, clippy and 31 tests pass).
- Wave 2 threads each work on their own branch from `main`: `m02-workspace-host-detection` here, `m07-catalog-pipeline` and `m08-licensing-service` in the cloud repo `~/Development/products/svalbarddb-cloud` (local only, no remote).

## Uncommitted work

None.

## Running

None.

## Waiting on Mike

- Register svalbarddb.com ([0012](decisions/0012-domain.md)) before milestones 07 and 08 deploy.
- Push this repo and create the private `svalbarddb-cloud` GitHub repo, when wanted. Nothing is pushed yet.
- AWS deploys, real signing keys and Stripe setup for 07 and 08 wait on Mike; the threads build and test everything locally first.
- Open product decisions: none in the [milestone index](milestones/README.md#open-decisions).

## Next

Wave 2, one T3 thread each: [02](milestones/02-workspace-host-detection.md), [07](milestones/07-catalog-pipeline.md), [08](milestones/08-licensing-service.md). After 02 merges: 03, 04 and 08b (licensing client). Merged milestones launch the next wave themselves.
