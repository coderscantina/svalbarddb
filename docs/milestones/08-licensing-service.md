# Milestone 08: Licensing service

## Outcome

A Stripe checkout produces a license key by email. `svalbard activate` exchanges it for a signed entitlement that verifies offline, up to 5 devices, with self-serve deactivate. Refunds and disputes revoke the key through the next catalog.

## Dependencies and ownership

Requires 01. Cloud engineer owns the cloud repo's `crates/lambda-*/` and the licensing part of `infra/`. Client engineer owns `crates/core/src/license/` and the `activate` and `deactivate` subcommands.

## Work

1. Implement the [entitlement contract](../contracts/entitlement.md) API as Rust Lambdas built with cargo-lambda behind CloudFront.
2. DynamoDB tables `licenses`, `activations`, `stripe_events`, per stage.
3. Stripe webhook: timing-safe signature check, idempotency by event id, key issuance and email on checkout, revocation on refund and dispute.
4. Client: activate, deactivate, store the token in the OS config dir and on the kit, verify offline.
5. Rate limiting and WAF on activation, errors without internals, no request bodies in logs.

## Acceptance criteria

- Tests against DynamoDB Local and recorded Stripe events cover issue, activate, sixth-device refusal, deactivate, replayed webhook and refund.
- A token from staging verifies with networking disabled, and a token with one changed byte fails.
- A refunded key appears as a hash in the next catalog's `revoked_licenses` and the client drops Pro access.
- `cdk synth` produces separate staging and production stacks.

## Evidence and handoff

Report at `evidence/m08-licensing-service.md`. Consumed by 10 and 11.
