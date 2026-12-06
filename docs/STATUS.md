# Status

Updated 2026-12-06. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestones 01 and 02 merged (schema crate, fixtures, `svalbard-core` host and storage, `svalbard-cli` with `svalbard host`, CI workflow; fmt, clippy and 46 tests pass on macOS arm64 with rustc 1.100.0). Also holds the schema change for 07 (`CatalogSource` in `svalbard-schema`).
- `m01-contracts-fixtures`: merged, its worktree at `~/.t3/worktrees/svalbarddb/m01-contracts-fixtures-*` is clean. The M01 thread can remove both.
- Wave 3 threads each work on their own branch from `main`: `m03-planner`, `m04-sync-engine`, `m08b-licensing-client`. In the cloud repo `~/Development/products/svalbarddb-cloud` (local only, no remote), 07 is merged into its `main` and 08 runs in its own thread.

## Uncommitted work

None.

## Running

None.

## Waiting on Mike

- Push this repo so CI runs on all four platforms, and run `svalbard host` on a Windows or Linux machine with a discrete GPU as the second M02 reference host. Nothing is pushed yet.
- Create the private `svalbarddb-cloud` GitHub repo, when wanted.
- Register svalbarddb.com ([0012](decisions/0012-domain.md)) before milestones 07 and 08 deploy. SECURITY and the code of conduct point at GitHub private advisories until there is a mail address.
- `LICENSE` names Michael Wallner as licensor, as gh0st does. Say if it should be Coders Cantina.
- AWS deploys, real signing keys and Stripe setup for 07 and 08. The cloud repo's `docs/STATUS.md` lists the exact secrets, key files and role variable 07 needs.
- Open product decisions: none in the [milestone index](milestones/README.md#open-decisions).

## Next

Wave 3: [03 planner](milestones/03-planner.md), [04 sync engine](milestones/04-sync-engine.md) and [08b licensing client](milestones/08-licensing-service.md), one thread each. [09 seed catalog](milestones/09-seed-catalog.md) runs in the cloud repo now that 07 has merged. Then 05 and 06 once 03 and 04 merge. Build with `cargo +1.100.0` (see AGENTS.md gotchas).
