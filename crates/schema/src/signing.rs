use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::Serialize;
use serde_json::Value;

use crate::Error;
use crate::catalog::Catalog;

/// Public keys `svalbard` trusts, by key id.
#[derive(Debug, Clone, Default)]
pub struct KeyRing {
    keys: Vec<(String, VerifyingKey)>,
}

impl KeyRing {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key_id: impl Into<String>, key: VerifyingKey) {
        let key_id = key_id.into();
        self.keys.retain(|(id, _)| *id != key_id);
        self.keys.push((key_id, key));
    }
}

/// Serializes with object keys sorted by their UTF-8 bytes and no whitespace.
/// The result is the exact byte string that gets signed and published.
pub fn to_canonical_json<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, Error> {
    let mut value = serde_json::to_value(value)?;
    sort_keys(&mut value);
    Ok(serde_json::to_vec(&value)?)
}

fn sort_keys(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.sort_keys();
            map.values_mut().for_each(sort_keys);
        }
        Value::Array(items) => items.iter_mut().for_each(sort_keys),
        _ => {}
    }
}

/// Signs `bytes` and returns the detached signature as base64.
pub fn sign_bytes(bytes: &[u8], key: &SigningKey) -> String {
    BASE64.encode(key.sign(bytes).to_bytes())
}

/// Checks a detached base64 signature over `bytes` against every key in the ring and
/// returns the id of the key that verified it. Surrounding whitespace in `signature` is ignored.
pub fn verify_bytes<'r>(
    bytes: &[u8],
    signature: &str,
    ring: &'r KeyRing,
) -> Result<&'r str, Error> {
    let raw = BASE64.decode(signature.trim())?;
    let signature = Signature::from_slice(&raw).map_err(|_| Error::InvalidSignature)?;
    ring.keys
        .iter()
        .find(|(_, key)| key.verify_strict(bytes, &signature).is_ok())
        .map(|(id, _)| id.as_str())
        .ok_or(Error::BadSignature)
}

/// Returns the bytes to publish as `catalog-<tier>.json` and the base64 content of its
/// `.sig` file.
pub fn sign_catalog(catalog: &Catalog, key: &SigningKey) -> Result<(Vec<u8>, String), Error> {
    let json = to_canonical_json(catalog)?;
    let signature = sign_bytes(&json, key);
    Ok((json, signature))
}

/// Verifies the published catalog bytes first and parses them only when the signature holds.
pub fn verify_catalog(json: &[u8], signature: &str, ring: &KeyRing) -> Result<Catalog, Error> {
    verify_bytes(json, signature, ring)?;
    Ok(serde_json::from_slice(json)?)
}

/// Reads a base64 32-byte Ed25519 seed, as in `fixtures/keys/test-signing.key`.
pub fn signing_key_from_base64(seed: &str) -> Result<SigningKey, Error> {
    let bytes = decode_32(seed)?;
    Ok(SigningKey::from_bytes(&bytes))
}

/// Reads a base64 32-byte Ed25519 public key, as in `fixtures/keys/test-signing.pub`.
pub fn verifying_key_from_base64(key: &str) -> Result<VerifyingKey, Error> {
    let bytes = decode_32(key)?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| Error::InvalidKey)
}

fn decode_32(text: &str) -> Result<[u8; 32], Error> {
    BASE64
        .decode(text.trim())?
        .try_into()
        .map_err(|_| Error::InvalidKey)
}
