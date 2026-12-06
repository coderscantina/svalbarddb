# 0007: CLI and TUI in v1, gpui app after v1

Status: Adopted by Mike on 2026-12-06

## Problem
Which interface ships first.

## Constraints
One engine for all interfaces. Prebuilt drives already serve non-developers in v1.

## Choice
v1 ships `svalbard` with scriptable subcommands and a ratatui wizard, both on `svalbard-core`. The gpui app follows as milestone 12 on the same core, designed with the `app-design` skill.

## Rejected alternatives
- Both in v1: roughly doubles UI work before the first sale.
- gpui first.

## Consequences
`svalbard-core` exposes everything the app will need: no logic in the CLI crate beyond argument parsing and rendering.

## Affected contracts
None.
