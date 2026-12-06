# Status

Updated 2026-12-06. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestones 01, 02, 03, 04 and 08b merged (schema crate with kit paths, fixtures with a fake licensing API, `svalbard-core` host, storage, plan, license, trust, catalog cache, sync and verify, `svalbard-cli` with `host`, `plan`, `activate`, `deactivate`, `sync` and `verify`, CI workflow; fmt, clippy and 73 tests pass on macOS arm64 with rustc 1.100.0, plus one ignored 1 GiB throughput test). Also holds the schema change for 07 (`CatalogSource` in `svalbard-schema`).
- `m01-contracts-fixtures`: merged, its worktree at `~/.t3/worktrees/svalbarddb/m01-contracts-fixtures-*` is clean. The M01 thread can remove both.
- Wave 4: `m05-update-self-update` and `m06-tui-wizard` work on their own branches from `main`, one thread each. They share `crates/core/src/lib.rs`, `crates/cli/src/main.rs` and the root `Cargo.toml`; whoever merges second reconciles.
- Cloud repo `~/Development/products/svalbarddb-cloud` (local only, no remote): 07 and 08 merged into its `main`; 09 runs there.

## Uncommitted work

None.

## Running

None.

## Waiting on Mike

- Push this repo so CI runs on all four platforms, and run `svalbard host` on a Windows or Linux machine with a discrete GPU as the second M02 reference host. Nothing is pushed yet.
- Create the private `svalbarddb-cloud` GitHub repo, when wanted.
- Register svalbarddb.com ([0012](decisions/0012-domain.md)) before milestones 07 and 08 deploy. SECURITY and the code of conduct point at GitHub private advisories until there is a mail address.
- `LICENSE` names Michael Wallner as licensor, as gh0st does. Say if it should be Coders Cantina.
- The production public key (`key_id` `2026-1`) for `PRODUCTION_KEYS` in `crates/core/src/trust.rs`. Until then release builds verify no entitlement or catalog; debug builds trust the fixture key.
- AWS deploys, real signing keys, Stripe and SES setup for 07 and 08. The cloud repo's `docs/STATUS.md` lists the exact secrets, key files, endpoints and role variable they need.
- Open product decisions: none in the [milestone index](milestones/README.md#open-decisions).

## Next

Wave 4: [05 update and self-update](milestones/05-update-self-update.md) and [06 TUI wizard](milestones/06-tui-wizard.md) run now. [09 seed catalog](milestones/09-seed-catalog.md) runs in the cloud repo. 10 starts once 05 merges. 04 left contract requests in the [known gaps](milestones/README.md#known-gaps): a catalog field for archive extraction, and `deny_unknown_fields` on `Lock` and the catalog types against the compatibility promise. Build with `cargo +1.100.0` (see AGENTS.md gotchas).
