# Milestone 06: TUI wizard

## Outcome

Running `svalbard` with no arguments opens a ratatui wizard: pick or detect host profiles, pick the drive, choose slots and variants with live fit and size, review, sync, and see progress. It also activates a Pro key and opens an existing kit for update.

## Dependencies and ownership

Requires 03 and 04. 05 for the update screen. Client engineer owns `crates/cli/src/tui/`.

## Work

1. Wizard steps: profiles, storage, slots, review, sync with progress. Each step maps to CLI flags so the wizard is never the only way.
2. Live fit and size per slot as the user toggles, with the planner's "does not fit" reasons.
3. License entry with offline check-symbol validation before activation.
4. Open an existing kit and show its update diff.
5. Follow the [TUI defaults](../technical-briefing.md#tui-defaults): terminal colors, 80x24 minimum.

## Acceptance criteria

- A first-time user builds a two-profile fixture kit from the wizard alone.
- The wizard works at 80x24 and in a light and a dark terminal theme.
- Every wizard choice can be reproduced with a printed CLI command at the review step.

## Evidence and handoff

Report at `evidence/m06-tui-wizard.md` with screenshots at 120x36 in `evidence/m06/`. Consumed by 11.
