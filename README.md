# SvalbardDB

An offline AI emergency kit on a drive. The `svalbard` command plans which models, runners and offline libraries fit a drive for the machines you want to serve, downloads and verifies them, and keeps the kit current from any machine with `svalbard update`. Chat, coding, images, speech and Wikipedia keep working when the internet does not.

SvalbardDB is pre-release. Milestone 02 adds the workspace and host detection; planning, downloads and updates follow. The [milestone index](docs/milestones/README.md) tracks where it stands.

## Use

```sh
cargo run -p svalbard-cli -- host
```

`svalbard host` shows this machine as a host profile: platform, RAM, GPU vendor, dedicated VRAM and unified memory, plus the mounted volumes a kit can go on. Values the OS does not report show as unknown and are never guessed.

| Flag | Effect |
| --- | --- |
| `--json` | Print only the host profile, in the [kit layout contract](docs/contracts/kit-layout.md#host-profiles) format. Fails and names the flags to pass when a value is unknown. |
| `--catalog <FILE>` | Read templates from a compiled catalog and show the one nearest to this machine. |
| `--template <ID>` | Describe that template instead of this machine. |
| `--id`, `--label` | Name the profile. Default: the host name. |
| `--platform`, `--ram-gb`, `--vram-gb`, `--unified-gb`, `--gpu` | Override a value. `0` GB means none. |

## Build

You need Rust 1.95 or later.

```sh
git clone https://github.com/coderscantina/svalbarddb.git
cd svalbarddb
cargo build -p svalbard-cli
```

| Crate | Owns |
| --- | --- |
| `crates/schema` | `svalbard-schema`: catalog, lock and entitlement types, canonical JSON, signing |
| `crates/core` | `svalbard-core`: host detection and storage targets, later planning, sync and update |
| `crates/cli` | `svalbard-cli`: the `svalbard` binary |
| `fixtures/server` | `svalbard-fixtures`: the fixture catalog builder and local server for tests |

## Docs

[docs/README.md](docs/README.md) has the reading order: briefing, contracts, milestones and decisions. [CONTRIBUTING.md](CONTRIBUTING.md) covers checks and commits, [SECURITY.md](SECURITY.md) how to report a vulnerability.

## License

[FSL-1.1-Apache-2.0](LICENSE): source-available, each version becomes Apache 2.0 two years after its release.
