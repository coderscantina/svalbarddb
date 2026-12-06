# 0010: Copy gh0st's workspace and release pipeline, calver

Status: Adopted by Mike on 2026-12-06

## Problem
Which repo the workspace layout and release pipeline start from.

## Constraints
CLI now, gpui app later on one engine. Signed, notarized macOS builds.

## Choice
Copy gh0st: flat `crates/*` workspace with shared dependencies, calver `release.sh`, tag check, signed and notarized release workflow with Homebrew output. Add ratatui, Windows and Linux builds and the self-update manifest.

## Rejected alternatives
- shot-studio: heavier gpui setup, better if the GUI came first.

## Consequences
gh0st has no self-update, so milestone 05 builds it.

## Affected contracts
None.
