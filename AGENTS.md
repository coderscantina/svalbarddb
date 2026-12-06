# SvalbardDB agent guide

SvalbardDB builds an offline AI emergency kit on a drive. The `svalbard` CLI and TUI detect or take host profiles (RAM, VRAM, GPU, OS), plan which models, runners and offline libraries fit the drive, download and verify them, and keep the kit current with `svalbard update` from any machine. It is for people who want chat, coding, images, speech and Wikipedia to keep working when the internet does not, and it competes with LLM-only bundles such as GSN Offline.

## Start here

Read [docs/README.md](docs/README.md) and follow its reading order. The technical briefing owns scope, the milestone index owns sequence and status, and the development workflow owns how you take, change and hand back work. Read [docs/STATUS.md](docs/STATUS.md) before starting.

## Rules that apply to every task

- Work from an assigned milestone or brief. Before editing, state the files you own, the interface you consume, the behavior you add and the check that proves it.
- Stay inside your file ownership. Changes to shared files (the `svalbard-schema` crate, the contracts in `docs/contracts/`, `Cargo.toml` workspace dependencies) go to their owner as a request.
- The contracts in `docs/contracts/` and the `svalbard-schema` crate change together, additively, and only with a note in your report.
- Tests never touch the public internet. Downloads, catalogs and the licensing API run against local fixtures.
- Scope changes, relaxed targets, anything touching signing keys, license keys or customer data go to Mike. Routine choices inside the contract are yours.
- A subagent in its own worktree commits its checked task to its task branch. Everything else waits until Mike asks for a commit.
- Hand back with the [completion report](docs/development-workflow.md#completion-report).

## Checks

Once milestone 02 scaffolds the workspace, run the checks for the crates you changed:

- Rust: `cargo fmt -p <crate>`, `cargo clippy -p <crate> -- -D warnings`, `cargo test -p <crate>`.
- Give each worktree its own `CARGO_TARGET_DIR` under `~/Development/products/.cargo-target/svalbarddb-<branch>`.

Documentation names a command only after the code adds it.

## Demo

The fixture server stands in for the catalog CDN. Data dir `fixtures/`, port 8765, details in [fixtures/README.md](fixtures/README.md).

```sh
cargo run -p svalbard-fixtures -- serve --port 8765
curl -s http://127.0.0.1:8765/catalog-free.json | head -c 200
curl -s -D - -o /dev/null -H 'Range: bytes=0-99' http://127.0.0.1:8765/files/library/wikipedia-en/nopic/wikipedia_en_all_nopic_2026-11.zim
curl -s -X POST http://127.0.0.1:8765/_fault -d '{"path": "/catalog-free.json", "fault": {"kind": "server_error"}}'
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8765/catalog-free.json
curl -s -X POST http://127.0.0.1:8765/_fault -d '{"path": "/catalog-free.json", "fault": null}'
```

The test license keys are in the fixtures README. After editing the fixture catalog sources, run `cargo run -p svalbard-fixtures -- build`.

## Gotchas

One line for each trap that cost an agent time and that no config reveals.

- The workspace needs rustc 1.95 (sysinfo 0.40). Mike's local `stable` is 1.92: run cargo as `cargo +1.100.0`.

## Writing

Plain words, sentence case headings, straight quotes, no em dashes. Gitmoji commits with a lowercase plain-language subject, for example `✨ plan a kit for two host profiles`.
