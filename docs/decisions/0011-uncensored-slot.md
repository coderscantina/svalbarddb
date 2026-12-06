# 0011: Uncensored models as an opt-in slot

Status: Adopted by Mike on 2026-12-06

## Problem
The video recommends keeping an uncensored copy next to stock models. These carry brand and payment-processor risk.

## Constraints
No mirror, so we never host the files. Stripe's acceptable use policy applies to what we sell.

## Choice
Keep `chat-uncensored` as a separate slot that is off by default, downloads from upstream only, and never ships on prebuilt drives. Image picks follow the same rule. Stripe's acceptable use policy is checked before launch (milestone 11).

## Rejected alternatives
- Leave the slot out entirely.
- Treat uncensored variants as normal `chat` entries.

## Consequences
The slot is Pro and opt-in. If Stripe's policy forbids it, the catalog drops the slot and this record is superseded.

## Affected contracts
[Catalog](../contracts/catalog.md) slots.
