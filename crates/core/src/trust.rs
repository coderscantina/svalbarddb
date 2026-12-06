//! The public keys built into `svalbard`. One key ring verifies catalogs, entitlements and
//! the release manifest.

use svalbard_schema::KeyRing;

/// Key id and base64 public key of every production key. Adding or rotating one needs
/// Mike's approval. The private seed of `2026-1` lives in the Secrets Manager secret
/// `svalbarddb/production/signing-key`.
const PRODUCTION_KEYS: &[(&str, &str)] =
    &[("2026-1", "rBmpbyPCkNX6Nf7FYKAG5HCRbAKrZUFAqWR56H2l/Z0=")];

/// The fixture test key. Compiled into debug builds only, so tests and demos run against the
/// local fixture server while release builds never trust it. The `test-key` feature also
/// compiles it into a release build, for the test release that proves self-update across
/// platforms without real keys. Published releases never enable it.
#[cfg(any(debug_assertions, feature = "test-key"))]
const DEBUG_KEYS: &[(&str, &str)] = &[(
    "test-1",
    include_str!("../../../fixtures/keys/test-signing.pub"),
)];
#[cfg(not(any(debug_assertions, feature = "test-key")))]
const DEBUG_KEYS: &[(&str, &str)] = &[];

/// The keys this build trusts.
pub fn key_ring() -> KeyRing {
    let mut ring = KeyRing::new();
    for (id, key) in PRODUCTION_KEYS.iter().chain(DEBUG_KEYS) {
        let key = svalbard_schema::verifying_key_from_base64(key)
            .expect("built-in public keys are valid");
        ring.insert(*id, key);
    }
    ring
}
