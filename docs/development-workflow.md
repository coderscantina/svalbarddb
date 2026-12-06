# Development workflow

How work is taken, changed and handed back in SvalbardDB. It covers both repos: the public `svalbarddb` workspace and the private `svalbarddb-cloud`.

## Begin an assignment

1. Read your milestone brief, the briefs it depends on, and the decisions and contracts it links.
2. Read [STATUS.md](STATUS.md) and reconcile it with git.
3. State the files you own, the interface you consume, the behavior you add and the check that proves it.

One task is one usable behavior, small enough to review in one pass. Briefs are written for an agent that knows nothing of earlier conversations.

## Roles and module ownership

Roles are responsibilities, not people. One agent can hold several.

- **Contract owner:** `svalbard-schema` and `docs/contracts/`. Reviews every schema change.
- **Client engineer:** detection, planner, sync, update, verify, CLI and TUI.
- **Cloud engineer:** catalog pipeline, Lambdas, CDK, release bucket.
- **Curator:** catalog TOML entries, tested profile evidence. Works with Mike on picks.
- **Release owner:** release workflow, signing, drive fulfillment runbook.

| Module | Owned paths | Owner | Interface and test surface |
| --- | --- | --- | --- |
| Schema | `crates/schema/` | Contract owner | Serde types, round-trip and signature tests over fixtures |
| Detection and profiles | `crates/core/src/host/` | Client engineer | `HostProfile` from the current machine, template lookup |
| Planner | `crates/core/src/plan/` | Client engineer | Pure function: catalog + profiles + storage + selection to plan |
| Sync, update, verify | `crates/core/src/sync/`, `crates/core/src/update/`, `crates/core/src/verify/` | Client engineer | Against the local fixture server |
| Entitlement client | `crates/core/src/license/` | Client engineer | Offline token verification, activate and deactivate against a fake API |
| CLI and TUI | `crates/cli/` | Client engineer | Subcommands and ratatui wizard, no logic beyond core calls |
| Fixtures | `fixtures/` | Contract owner | Fixture catalog, tiny fake files, test signing key, local server |
| gpui app | `crates/app/` | Client engineer | Post-v1, milestone 12 |
| Catalog sources and pipeline | cloud: `catalog/`, `crates/catalog-build/` | Curator, cloud engineer | Builds and signs JSON from TOML |
| Licensing Lambdas | cloud: `crates/lambda-*/` | Cloud engineer | Tests against DynamoDB Local and Stripe fixtures |
| Infra | cloud: `infra/` | Cloud engineer | CDK synth per stage |
| Release | `.github/workflows/`, `scripts/release.sh` | Release owner | Tag check, signed builds, signed self-update manifest |

Paths are planned. Milestones 01, 02 and 07 create them.

## Shared changes

- `svalbard-schema` and `docs/contracts/` change together, additively within schema version 1, through the contract owner. The cloud repo picks up schema changes by git tag.
- Workspace dependencies in the root `Cargo.toml` change through whoever runs the milestone that needs them, noted in the report.
- Public signing keys built into the binary change only with Mike's approval.

## Parallel work

- One git worktree and task branch per implementing subagent, under `.claude/worktrees/`.
- Each worktree gets its own `CARGO_TARGET_DIR` under `~/Development/products/.cargo-target/svalbarddb-<branch>`. Check free disk before starting parallel work and clear those dirs at closeout.
- Task branches merge into one integration branch. Worktrees and merged branches are removed at closeout. Mike decides when the integration branch merges into `main`.

## Decisions

Write a record in `docs/decisions/` when a choice affects several modules or both repos. Relaxing scope or targets, pricing, licensing terms and anything touching keys or customer data is Mike's decision: propose it, add it to the milestone index's open decisions, and continue with work that doesn't depend on it.

## Testing

- Correctness uses the fixture catalog, tiny fake files and the local fixture server. Tests never hit the public internet.
- Capacity uses a generated catalog (thousands of entries, three profiles) for planner timing and a sparse multi-GB file for download and verify throughput.
- Interruption tests kill a sync mid-file and resume it.
- The clock is injectable for entitlement and catalog dates.
- Lambdas are tested against DynamoDB Local and recorded Stripe events.
- A TUI milestone closes with screenshots at 120x36 in its evidence folder.

## Completion report

- Behavior added and files changed.
- Interface or contract changes, and who must act on them.
- Checks run with their results, including failed and unavailable ones.
- Evidence locations.
- Remaining work and known gaps, added to the [milestone index](milestones/README.md#known-gaps).
