# 0002: Free CLI, Pro lifetime at 19.90 EUR, 1 TB drive at 199 EUR

Status: Adopted by Mike on 2026-12-06

## Problem
How SvalbardDB makes money while undercutting GSN Offline ($49 to $97 downloads, $377 for a 1 TB SSD).

## Constraints
The kit must keep working with no server. Buyers expect "pay once, own it" for a disaster tool.

## Choice
- Free: the full CLI and TUI with the community catalog.
- Pro: 19.90 EUR once, lifetime catalog updates. Unlocks the Pro catalog (tested profiles and the entries marked `tier = "pro"`).
- Prebuilt drive: 1 TB SSD for 199 EUR, flashed by hand with `svalbard`, includes a Pro key.
- Stripe as merchant of record handles payment and EU VAT.

## Rejected alternatives
- Yearly subscription: fits the "own it in a disaster" pitch worse.
- 19.90 plus optional yearly renewal: Mike chose lifetime.
- Paid binary only, personal tool first.

## Consequences
Revenue is one-time, so catalog curation cost must stay low ([0003](0003-signed-static-catalog.md)). The free vs Pro split of entries is in [0013](0013-free-vs-pro.md).

## Affected contracts
[Entitlement](../contracts/entitlement.md), [catalog](../contracts/catalog.md) `tier`.
