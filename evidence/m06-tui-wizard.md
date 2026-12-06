# M06 evidence: TUI wizard

Source revision: branch `m06-tui-wizard`, wizard at `6824746`, merged with `main` (milestone 05 and the production key) at `3bcf9de`, update screen at `3c7b3a3`, plus the docs commit that adds this report. Machine: MacBookPro18,1 (M1 Pro, 32 GB), macOS 27.2.1 arm64. Toolchain: rustc 1.100.0 (`cargo +1.100.0`), ratatui 0.30.2 with its crossterm backend. Run on 2026-12-06.

## Commands

```sh
cargo fmt --all --check                                  # clean
cargo clippy --workspace --all-targets -- -D warnings    # clean
cargo test --workspace --locked                          # 97 passed, 1 ignored (throughput)
SVALBARD_SCREENSHOTS=evidence/m06 cargo test -p svalbard-cli tui::tests   # writes the screenshots
```

Plus one manual run of the debug binary in tmux at 80x24 against `svalbard-fixtures serve --port 8765`: `svalbard wizard --catalog-url http://127.0.0.1:8765/catalog-free.json` opens on the profiles step with this machine detected and both fixture templates listed.

## What the wizard does

`svalbard` with no arguments in a terminal, or `svalbard wizard [--catalog-url URL] [--kit DIR] [--api URL]`, opens five steps: profiles (this machine, catalog templates, extra platforms), storage (kit folder or a mounted volume, capacity override, reserve, languages), slots (entries toggled with live plan, per-profile variant, bytes added, the planner's reasons and suggestions, a used/budget gauge), review (summary and the CLI commands), and sync (progress, retries, failures, then offline verify). `L` opens the license screen from any step before sync. A kit folder that holds a lock opens the kit screen: tier, revision, profiles, entries, present and pending files, with continue sync, verify, check for updates (the 05 diff: added, changed, kept with reason, unchanged, bytes to download, then apply and sync) and plan a new kit.

`svalbard plan` gained `--catalog-url` as an alternative to `--catalog`, so the printed commands work with no catalog on disk.

## Tests

In `crates/cli/src/tui/tests.rs`, against `FixtureServer`:

- `a_first_time_user_builds_a_two_profile_kit`: key events alone pick two templates and an extra platform, a temp folder with a capacity override, entries, review and sync; the kit verifies valid.
- `the_review_commands_build_the_same_kit`: the commands shown at review run through `sh` with the real binary and produce a lock equal to the wizard's apart from kit id and timestamps.
- `every_step_renders_at_80x24_and_120x36`: every screen renders at both sizes with its key content, a misfit is visible on slots, and 79x24 and 80x23 show "svalbard needs at least 80x24".
- `license_keys_are_checked_offline_before_activation`: a wrong check symbol queues no request and writes no config; `SVAL-VA1D-TEST-0007` then activates and turns Pro on.
- `the_wizard_uses_only_terminal_colors`: no `Color::Rgb` or `Color::Indexed` in `crates/cli/src/tui/`.
- `an_update_shows_its_diff_and_applies_to_a_valid_kit`: a synced kit, then a catalog with a changed kokoro-82m and a vanished wikipedia-en, shows the right groups; applying leaves a kit that verifies valid with wikipedia-en kept.
- `a_catalog_for_a_newer_client_points_to_svalbard_update`: the diff is refused with the `svalbard update` hint and the lock is unchanged.
- `a_pro_activation_plans_from_the_pro_catalog`: after activation the wizard loads the Pro catalog through the licensing API and offers `osm-at`.

## Acceptance criteria

| Criterion | Result | Evidence |
| --- | --- | --- |
| A first-time user builds a two-profile fixture kit from the wizard alone | Pass | `a_first_time_user_builds_a_two_profile_kit`, driven by key events only, ends with `verify` valid. |
| The wizard works at 80x24 and in a light and a dark terminal theme | Pass | `every_step_renders_at_80x24_and_120x36` and the tmux run at 80x24. Colors are `Reset`, the 16 named ANSI colors and modifiers only (`the_wizard_uses_only_terminal_colors`), so the terminal's theme decides them. The screenshots render every screen through a dark and a light palette; all were read as PNG and none has invisible text. |
| Every wizard choice can be reproduced with a printed CLI command at the review step | Pass for free catalogs | `the_review_commands_build_the_same_kit`. A plan from the Pro catalog cannot be reproduced: the review step says so, see gaps. |

## Screenshots

`evidence/m06/`, 120x36 unless named otherwise, each in `-dark.svg` and `-light.svg`: `profiles`, `storage`, `slots` (with a "does not fit" entry and its smaller-variant suggestion), `slots-80x24`, `review`, `sync`, `license`, `kit`, `kit-update`. They are rendered from a ratatui `TestBackend`, not captured from a terminal emulator.

## Not verified

- Windows and Linux terminals. The command replay test is unix-only (`sh`), and the printed `mkdir -p` and quoting are POSIX.
- Real light and dark terminal emulators: the themes are proven through the palette renders and the color rule, not by screenshots of Ghostty or Terminal.app.
- A real catalog CDN or licensing API; everything ran against the fixture server.

## Gaps

- The review commands plan from the free catalog. `svalbard plan` and `sync` cannot fetch the Pro catalog from an activated license, and its signed URL is short-lived, so a Pro plan has no command equivalent yet.
- Variants are shown, not chosen, until `Selection` can pin one (03).
- When a library entry vanishes, core's `update::diff` lists its runner files as "kept, no longer planned", which makes the update screen noisy (05).
