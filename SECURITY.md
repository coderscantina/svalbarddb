# Security policy

## Supported versions

SvalbardDB uses calver (`YYYY.M.D`). Only the latest release gets security fixes.

## Reporting a vulnerability

Don't open a public issue. Report it privately through [GitHub security advisories](https://github.com/coderscantina/svalbarddb/security/advisories/new).

Include what the problem is, how to reproduce it, the impact and the affected versions. You get an answer within a week. We aim to fix critical problems quickly and credit you in the advisory unless you prefer not to be named. Please give us time to fix the problem before you disclose it.

## What to know when you use SvalbardDB

- **Signatures.** Catalogs, entitlements and self-updates are signed with Ed25519 and verified offline against keys built into `svalbard`. A file that fails verification is not used.
- **Licenses.** Activation sends the license key, a random device id and a device label. No email, no hardware serials.
- **Telemetry.** There is none.
