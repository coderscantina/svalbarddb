# Contributing to SvalbardDB

Bug reports, feature requests and pull requests are welcome.

Read [docs/README.md](docs/README.md) for the scope and [docs/decisions](docs/decisions) for what is already settled. Please don't reopen those in a pull request, open an issue first.

## Reporting bugs and suggesting features

For a bug, include the steps to reproduce, what you expected, what happened, your OS and the output of `svalbard --version` and `svalbard host`. For a feature, describe the problem it solves.

Report security problems as described in [SECURITY.md](SECURITY.md), not as issues.

## Setup

You need Rust 1.95 or later.

```sh
git clone https://github.com/coderscantina/svalbarddb.git
cd svalbarddb
cargo build -p svalbard-cli
```

Give each checkout or worktree its own build cache, or two checkouts overwrite each other's output:

```sh
export CARGO_TARGET_DIR=~/.cargo-target/svalbarddb-<branch>
```

## Checks

Run them for the crates you touched. CI runs them for the whole workspace on macOS arm64, Windows x64, Linux x64 and Linux arm64.

```sh
cargo fmt --all --check
cargo clippy -p <crate> --all-targets -- -D warnings
cargo test -p <crate>
```

Tests never touch the internet. Downloads and catalogs run against the fixture server in `fixtures/`, see [fixtures/README.md](fixtures/README.md).

## Commits

Use [gitmoji](https://gitmoji.dev/) with a lowercase plain-language subject, for example `✨ plan a kit for two host profiles`.

## License

By contributing you agree that your contribution is licensed under the [FSL-1.1-Apache-2.0](LICENSE).
