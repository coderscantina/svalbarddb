# Status

Updated 2026-12-06. Read by agents at the start of a thread; rewrite it before handing back.

## Branches

- `main`: branch of record. Milestones 01, 02, 03, 04, 05 and 08b merged (schema crate with kit paths and the release manifest, fixtures with a fake licensing API including `/catalog-url`, `svalbard-core` host, storage, plan, license, trust, catalog cache, sync, verify and update with self-update, `svalbard-cli` with `host`, `plan`, `activate`, `deactivate`, `sync`, `verify`, `update` and `prune`, CI workflow; fmt, clippy and 89 tests pass on macOS arm64 with rustc 1.100.0, plus one ignored 1 GiB throughput test). Also holds the schema change for 07 (`CatalogSource` in `svalbard-schema`).
- `m01-contracts-fixtures` and `m04-sync-engine`: merged, their worktrees under `~/.t3/worktrees/svalbarddb/` are clean. Their threads can remove them.
- Wave 4: 05 is merged and its branch removed. `m06-tui-wizard` works on its own branch; it merges second, so it reconciles `crates/core/src/lib.rs`, `crates/cli/src/main.rs` (05 made `main` return an `ExitCode` and added `update` and `prune`) and `crates/cli/Cargo.toml`. Its update screen uses `svalbard_core::update` (`diff`, `apply`) and `update::release`.
- Wave 5: `m10-release-fulfillment` starts from `main` in its own thread. It publishes the release manifest in `docs/contracts/release.md` and confirms the provisional catalog and release URLs.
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
- Production keys (key id `2026-1`) are in Secrets Manager in eu-west-1 and in Bitwarden; their public halves are built into `crates/core/src/trust.rs` and the cloud repo. The cloud CDK app targets eu-central-1, so its region needs settling before the first deploy (cloud repo STATUS). Delete the copies left in the macOS login Keychain once that is settled.
- AWS deploys, real signing keys, Stripe and SES setup for 07 and 08. The cloud repo's `docs/STATUS.md` lists the exact secrets, key files, endpoints and role variable they need.
- Open product decisions: none in the [milestone index](milestones/README.md#open-decisions).

## Next

[05 update and self-update](milestones/05-update-self-update.md) is complete ([evidence](../evidence/m05-update-self-update.md)). [06 TUI wizard](milestones/06-tui-wizard.md) and [10 release pipeline](milestones/10-release-fulfillment.md) run now; [09 seed catalog](milestones/09-seed-catalog.md) runs in the cloud repo. 11 waits for 01 to 10. 04 left contract requests in the [known gaps](milestones/README.md#known-gaps): a catalog field for archive extraction, and `deny_unknown_fields` on `Lock` and the catalog types against the compatibility promise. Build with `cargo +1.100.0` (see AGENTS.md gotchas).
