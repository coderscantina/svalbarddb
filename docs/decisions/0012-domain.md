# 0012: Register svalbarddb.com

Status: Adopted by Mike on 2026-12-06

## Problem
The API base URL, release bucket domain and site all assume svalbarddb.com. Nobody has confirmed it is registered.

## Constraints
The domain is pinned in the binary for catalog and API URLs.

## Choice
Register svalbarddb.com before milestone 07 pins any URL, with DNS per barkeep. Registration is Mike's action. Contracts use the domain as final.

## Rejected alternatives
None yet.

## Consequences
Milestones 07 and 08 deploy to production URLs only once the domain resolves.

## Affected contracts
[Entitlement](../contracts/entitlement.md) base URL, [catalog](../contracts/catalog.md) publishing.
