# 0013: Which entries are free and which are Pro

Status: Adopted by Mike on 2026-12-06

## Problem
The free tier must be useful enough to spread, and Pro must be worth 19.90 EUR.

## Constraints
The client is the same for both. The split is the `tier` field per catalog entry.

## Choice
Free is the core kit: the chat main and small models, Kokoro, whisper.cpp and English Wikipedia. Pro adds every other slot and entry, the tested hardware profiles, the uncensored opt-ins, the start page and lifetime catalog updates. The per-entry split is in the [seed catalog](../contracts/catalog-seed.md#free-and-pro).

## Rejected alternatives
- Everything free, Pro pays only for tested profiles and the start page: too little reason to pay.
- Free is the library only: useful, but it puts the whole AI pitch behind the paywall.

## Consequences
Milestone 09 sets the `tier` field of each seed entry from this split.

## Affected contracts
[Catalog](../contracts/catalog.md) `tier`.
