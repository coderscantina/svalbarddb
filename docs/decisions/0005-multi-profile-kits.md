# 0005: A kit serves several host profiles

Status: Adopted by Mike on 2026-12-06

## Problem
A family drive gets plugged into a 16 GB laptop and a 32 GB desktop.

## Constraints
Fit depends on RAM, VRAM, unified memory and OS. Storage is shared.

## Choice
A kit has one storage target and one or more host profiles, each detected from the current machine or picked from catalog templates. The planner picks a variant per slot and profile and fits the union of files plus per-platform runners and binaries into the drive.

## Rejected alternatives
- One profile per kit: simpler planner, a second machine means a second kit.

## Consequences
The planner deduplicates files across profiles. Runners and `svalbard` builds are needed for every platform in the kit.

## Affected contracts
[Kit layout](../contracts/kit-layout.md) profiles, [catalog](../contracts/catalog.md) fit rule.
