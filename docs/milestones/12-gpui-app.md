# Milestone 12: gpui app (post-v1)

## Outcome

Non-developers build, verify and update a kit in a native desktop app on the same `svalbard-core`, without a terminal.

## Dependencies and ownership

Requires 11. Client engineer owns `crates/app/` and `docs/design.md`.

## Work

1. Write `docs/design.md` with the `app-design` skill before any UI code. Drafted on 2026-12-08: [design.md](../design.md), with open questions and requests to core.
2. Add `crates/app` with gpui, pinned the way gh0st pins it.
3. Cover the wizard flow, kit overview, update and license screens.
4. Break the milestone into smaller briefs once v1 ships.

## Acceptance criteria

- Everything the TUI wizard does is possible in the app.
- No logic in `crates/app` that `svalbard-core` lacks.

## Evidence and handoff

Report at `evidence/m12-gpui-app.md` with screenshots in `evidence/m12/`.
