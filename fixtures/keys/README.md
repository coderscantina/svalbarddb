# Test signing keys

Test-only Ed25519 key pair with key id `test-1`. It signs the fixture catalog and test entitlement tokens. Never build these keys into a release binary and never use them to sign anything published.

- `test-signing.key`: base64 of the 32-byte secret seed.
- `test-signing.pub`: base64 of the 32-byte public key.

Load them with `svalbard_schema::signing_key_from_base64` and `verifying_key_from_base64`.
