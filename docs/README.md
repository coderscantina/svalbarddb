# SvalbardDB development handoff

SvalbardDB is a Rust CLI and TUI (`svalbard`) that plans, downloads, verifies and updates an offline AI emergency kit on a drive, backed by a signed hosted catalog and an offline-verifiable license. The first buyers are technical users preparing for outages, travel and vanished models, then non-developers through prebuilt drives and a later gpui app.

## Read in this order

1. [Technical briefing](technical-briefing.md): scope, architecture, compatibility, release requirements.
2. [Catalog contract](contracts/catalog.md): entry schema, slots, fit rules, signing, revocations.
3. [Kit layout contract](contracts/kit-layout.md): the drive tree, `svalbard.lock.json`, host profiles.
4. [Entitlement contract](contracts/entitlement.md): license keys, signed entitlements, the licensing API.
5. [Seed catalog](contracts/catalog-seed.md): the categories and software picks for v1.
6. [Release manifest contract](contracts/release.md): the signed manifest self-update reads.
7. [Milestone index](milestones/README.md): dependency order, parallel work, briefs.
8. [Development workflow](development-workflow.md): ownership, shared interfaces, completion evidence.
9. [App design](design.md): screens, visual rules and core requests for the gpui app. Read it for milestone 12.
10. [Decisions](decisions/): the records behind the briefing. Read the ones your milestone links.

## Requirements that drive the design

| Constraint | Consequence |
| --- | --- |
| The kit must work with no internet, forever | Catalog, lock file and entitlements are signed and verified offline. Runners and all OS builds of `svalbard` live on the drive. |
| Models vanish upstream and we run no mirror | The catalog marks entries `vanished`. `svalbard update` never deletes a local copy unless the user asks. |
| One drive serves several machines | A kit holds several host profiles. The planner picks variants per profile and fits the union into the drive size. |
| Updates must be cheap | The lock file is a content-addressed list. Update diffs catalog against lock and downloads only changed files. |
| Paid value is curation, the code is source-available | Public FSL repo for the client and schema. Private cloud repo for catalog sources, signing, Lambdas and infra. |
| A disaster tool can't depend on our server | Licenses verify offline with an Ed25519 public key built into `svalbard`. Revocations ride in the signed catalog. |

## References

Pinned in [sources/manifest.json](../sources/manifest.json): gh0st (workspace layout and release pipeline, coderscantina), ravn activate (licensing shape to improve on, private). Cited, not pinned: the Emergency AI Kit video (Dec 2026) and gsnoffline.com as the competitor.

## Evidence and status

Reports go under `evidence/` as `mNN-<slug>.md`, with screenshots in `evidence/mNN/`. A report states the source revision, command, fixture, machine, versions, result and what was not verified. Real model files, license keys, signing keys and customer data stay outside Git.
