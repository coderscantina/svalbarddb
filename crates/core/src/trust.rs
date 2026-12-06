//! The public keys built into `svalbard`. One key ring verifies catalogs and entitlements.

use svalbard_schema::KeyRing;

/// Release builds hold no key until the production key exists. Debug builds trust the
/// fixture test key `test-1`, so demos and tests run against the fixtures.
pub fn key_ring() -> KeyRing {
    #[allow(unused_mut)]
    let mut ring = KeyRing::new();
    #[cfg(debug_assertions)]
    ring.insert(
        "test-1",
        svalbard_schema::verifying_key_from_base64(include_str!(
            "../../../fixtures/keys/test-signing.pub"
        ))
        .expect("the fixture test key is a valid Ed25519 public key"),
    );
    ring
}
