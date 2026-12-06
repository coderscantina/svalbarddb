# Status

Updated 2026-12-06. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestones 01, 02, 03 and 08b merged (schema crate, fixtures with a fake licensing API, `svalbard-core` host, storage, plan, license and trust, `svalbard-cli` with `host`, `plan`, `activate` and `deactivate`, CI workflow; fmt, clippy and 63 tests pass on macOS arm64 with rustc 1.100.0). Also holds the schema change for 07 (`CatalogSource` in `svalbard-schema`).
- `m01-contracts-fixtures`: merged, its worktree at `~/.t3/worktrees/svalbarddb/m01-contracts-fixtures-*` is clean. The M01 thread can remove both.
- Wave 3: 03 and 08b are merged and their branches removed. `m04-sync-engine` works on its own branch from `main`. 04 adds `svalbard_schema::variant_dir`; the planner keeps a private copy in `crates/core/src/plan/mod.rs` that 04 switches to the schema one when it merges second. 04 adds `crates/core/src/trust.rs` too: 08b's copy has the same `key_ring()` shape, so whoever merges second reconciles the two files into one. In the cloud repo `~/Development/products/svalbarddb-cloud` (local only, no remote), 07 and 08 are merged into its `main`; 09 runs there.

## Uncommitted work

None.

## Running

None.

## Waiting on Mike

- Push this repo so CI runs on all four platforms, and run `svalbard host` on a Windows or Linux machine with a discrete GPU as the second M02 reference host. Nothing is pushed yet.
- Create the private `svalbarddb-cloud` GitHub repo, when wanted.
- Register svalbarddb.com ([0012](decisions/0012-domain.md)) before milestones 07 and 08 deploy. SECURITY and the code of conduct point at GitHub private advisories until there is a mail address.
- `LICENSE` names Michael Wallner as licensor, as gh0st does. Say if it should be Coders Cantina.
- The production public key (`key_id` `2026-1`) for `crates/core/src/trust.rs`. Until then release builds verify no entitlement or catalog; debug builds trust the fixture key.
- AWS deploys, real signing keys, Stripe and SES setup for 07 and 08. The cloud repo's `docs/STATUS.md` lists the exact secrets, key files, endpoints and role variable they need.
- Open product decisions: none in the [milestone index](milestones/README.md#open-decisions).

## Next

Wave 3: [03 planner](milestones/03-planner.md) is complete ([evidence](../evidence/m03-planner.md)) and [04 sync engine](milestones/04-sync-engine.md) is running; 08 (cloud) is complete except deploys; 08b is complete except a staging token ([evidence](../evidence/m08b-licensing-client.md)). [09 seed catalog](milestones/09-seed-catalog.md) runs in the cloud repo now that 07 has merged. Then 05 and 06 once 04 merges. Build with `cargo +1.100.0` (see AGENTS.md gotchas).
