# Milestone 11: Integrated release gate

## Outcome

v1 is proven end to end: a real 1 TB kit built from the production catalog with a Pro key works with Wi-Fi off on both reference hosts, and updates cleanly afterwards.

## Dependencies and ownership

Requires 01 to 10. Release owner owns `evidence/m11-release-gate.md`.

## Work

1. Buy a Pro key through Stripe in production. Activate on the Mac reference host.
2. Build a 1 TB kit for both reference profiles with every slot selected that fits, from the wizard.
3. Turn off Wi-Fi. Run `svalbard verify`, then launch every slot's runner with its model once on each reference host.
4. Turn Wi-Fi on, publish a catalog change, run `svalbard update` from the Windows host, and check that only the change downloads.
5. Check every [target](../technical-briefing.md#targets) and record the numbers.

## Acceptance criteria

- Every agreed target passes, with numbers in the report.
- Every slot on the kit launched offline on each reference host it fits, or the report says why not.
- No open known gaps marked as release blockers.
- Stripe's acceptable use policy checked against the uncensored opt-ins ([0011](../decisions/0011-uncensored-slot.md)), with the answer in the report.

## Evidence and handoff

Report at `evidence/m11-release-gate.md` with screenshots in `evidence/m11/`. Mike decides the launch.
