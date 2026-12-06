# 0004: No mirror of third-party files

Status: Adopted by Mike on 2026-12-06

## Problem
Models vanish from Hugging Face. Mirroring would keep them available but means redistributing third-party weights.

## Constraints
License and payment-processor risk, hosting cost, a one-time price.

## Choice
No mirror. Files download from upstream only. When upstream disappears, the catalog marks the entry `vanished`, it leaves new plans, and existing kits keep their copy. `svalbard update` never deletes a local file unless the user prunes.

## Rejected alternatives
- License-gated mirror for redistributable models.
- Mirror everything.

## Consequences
A kit is the user's own backup, which is the pitch: "stash it before it's gone". Prebuilt drives may only carry entries with `redistributable = true`, since we copy those files ourselves.

## Affected contracts
[Catalog](../contracts/catalog.md) `status`, [kit layout](../contracts/kit-layout.md) `kept`.
