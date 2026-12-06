# 0008: FSL-1.1-Apache-2.0 client, private cloud repo

Status: Adopted by Mike on 2026-12-06

## Problem
The client must be inspectable for trust, while the curated catalog and infrastructure are the product.

## Constraints
Competitors should not resell the client. Cloud code needs the shared schema types.

## Choice
Public `coderscantina/svalbarddb` under FSL-1.1-Apache-2.0: schema, core, CLI and TUI, later the gpui app, and these docs. Private `coderscantina/svalbarddb-cloud`: catalog TOML, build and signing pipeline, Lambdas, CDK. The cloud repo depends on `svalbard-schema` by git tag.

## Rejected alternatives
- MIT or Apache: allows reselling.
- BUSL-1.1: more legal surface.
- Closed source.
- One private monorepo with a public mirror, or one public repo with only the catalog private.

## Consequences
Schema changes are released by tag before the cloud repo can use them.

## Affected contracts
All three, through `svalbard-schema`.
