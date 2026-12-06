use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use svalbard_schema::{
    Catalog, Entitlement, Error, KeyRing, Plan, SigningKey, Tier, Timestamp, TokenFile,
    sign_catalog, sign_entitlement, signing_key_from_base64, to_canonical_json, verify_catalog,
    verify_entitlement, verifying_key_from_base64,
};

fn test_key() -> SigningKey {
    signing_key_from_base64(include_str!("../../../fixtures/keys/test-signing.key"))
        .expect("test key is a base64 seed")
}

fn ring() -> KeyRing {
    let mut ring = KeyRing::new();
    let public = verifying_key_from_base64(include_str!("../../../fixtures/keys/test-signing.pub"))
        .expect("test public key is base64");
    ring.insert("test-1", public);
    ring
}

fn now() -> Timestamp {
    "2026-12-07T00:00:00Z".parse().expect("valid timestamp")
}

fn small_catalog() -> Catalog {
    Catalog {
        schema: 1,
        revision: "2026.12.06.1".into(),
        issued_at: "2026-12-06T12:00:00Z".parse().expect("valid timestamp"),
        tier: Tier::Free,
        entries: Vec::new(),
        profiles: Vec::new(),
        revoked_licenses: vec!["ab".repeat(32)],
        minimum_client: "2026.12.0".into(),
    }
}

fn entitlement(key_id: &str) -> Entitlement {
    Entitlement {
        v: 1,
        license_hash: "cd".repeat(32),
        tier: Tier::Pro,
        plan: Plan::Lifetime,
        device_id: "0b9d7c5e-1a2b-4c3d-9e8f-7a6b5c4d3e2f".into(),
        device_label: "Home Mac".into(),
        issued_at: "2026-12-06T12:00:00Z".parse().expect("valid timestamp"),
        expires_at: None,
        key_id: key_id.into(),
    }
}

fn flip(bytes: &[u8], index: usize) -> Vec<u8> {
    let mut flipped = bytes.to_vec();
    flipped[index] ^= 0x01;
    flipped
}

#[test]
fn fixture_key_pair_matches() {
    let public = verifying_key_from_base64(include_str!("../../../fixtures/keys/test-signing.pub"))
        .expect("test public key is base64");
    assert_eq!(test_key().verifying_key(), public);
}

#[test]
fn canonical_json_sorts_keys_without_whitespace() {
    let value = serde_json::json!({ "b": 1, "a": { "d": [true, null], "c": "x" } });
    let bytes = to_canonical_json(&value).expect("serializes");
    assert_eq!(bytes, br#"{"a":{"c":"x","d":[true,null]},"b":1}"#);
}

#[test]
fn signed_catalog_verifies() {
    let catalog = small_catalog();
    let (json, sig) = sign_catalog(&catalog, &test_key()).expect("signs");
    assert_eq!(
        verify_catalog(&json, &sig, &ring()).expect("verifies"),
        catalog
    );
}

#[test]
fn any_changed_catalog_byte_fails() {
    let (json, sig) = sign_catalog(&small_catalog(), &test_key()).expect("signs");
    for index in 0..json.len() {
        assert!(
            verify_catalog(&flip(&json, index), &sig, &ring()).is_err(),
            "byte {index}"
        );
    }
    let raw_sig = BASE64.decode(&sig).expect("base64");
    for index in 0..raw_sig.len() {
        let bad_sig = BASE64.encode(flip(&raw_sig, index));
        assert!(
            verify_catalog(&json, &bad_sig, &ring()).is_err(),
            "sig byte {index}"
        );
    }
}

#[test]
fn signed_token_verifies() {
    let token = sign_entitlement(&entitlement("test-1"), &test_key()).expect("signs");
    let verified = verify_entitlement(&token, &ring(), now()).expect("verifies");
    assert_eq!(verified, entitlement("test-1"));
}

#[test]
fn any_changed_token_byte_fails() {
    let token = sign_entitlement(&entitlement("test-1"), &test_key()).expect("signs");
    let payload = BASE64.decode(&token.payload).expect("base64");
    for index in 0..payload.len() {
        let bad = TokenFile {
            payload: BASE64.encode(flip(&payload, index)),
            sig: token.sig.clone(),
        };
        assert!(
            verify_entitlement(&bad, &ring(), now()).is_err(),
            "payload byte {index}"
        );
    }
    let sig = BASE64.decode(&token.sig).expect("base64");
    for index in 0..sig.len() {
        let bad = TokenFile {
            payload: token.payload.clone(),
            sig: BASE64.encode(flip(&sig, index)),
        };
        assert!(
            verify_entitlement(&bad, &ring(), now()).is_err(),
            "sig byte {index}"
        );
    }
}

#[test]
fn token_key_id_must_name_the_signing_key() {
    let token = sign_entitlement(&entitlement("2026-1"), &test_key()).expect("signs");
    let error = verify_entitlement(&token, &ring(), now()).expect_err("wrong key id");
    assert!(matches!(error, Error::KeyIdMismatch { .. }), "{error}");
}

#[test]
fn unknown_key_fails() {
    let other = SigningKey::from_bytes(&[7; 32]);
    let token = sign_entitlement(&entitlement("test-1"), &other).expect("signs");
    let error = verify_entitlement(&token, &ring(), now()).expect_err("unknown key");
    assert!(matches!(error, Error::BadSignature), "{error}");

    let (json, sig) = sign_catalog(&small_catalog(), &other).expect("signs");
    assert!(matches!(
        verify_catalog(&json, &sig, &ring()),
        Err(Error::BadSignature)
    ));
}

#[test]
fn expired_token_fails_at_the_given_time() {
    let mut expiring = entitlement("test-1");
    expiring.expires_at = Some("2026-12-07T00:00:00Z".parse().expect("valid timestamp"));
    let token = sign_entitlement(&expiring, &test_key()).expect("signs");
    let before: Timestamp = "2026-12-06T23:59:59Z".parse().expect("valid timestamp");
    assert!(verify_entitlement(&token, &ring(), before).is_ok());
    let error = verify_entitlement(&token, &ring(), now()).expect_err("expired");
    assert!(matches!(error, Error::Expired(_)), "{error}");
}
