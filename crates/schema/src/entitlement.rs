use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ed25519_dalek::SigningKey;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::catalog::Tier;
use crate::signing::{KeyRing, sign_bytes, to_canonical_json, verify_bytes};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Plan {
    Lifetime,
}

/// The signed entitlement payload returned by activation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entitlement {
    pub v: u32,
    /// [`crate::LicenseKey::hash`] of the key this entitlement was issued for.
    pub license_hash: String,
    pub tier: Tier,
    pub plan: Plan,
    pub device_id: String,
    pub device_label: String,
    pub issued_at: Timestamp,
    /// `None` (serialized as `null`) for lifetime plans.
    pub expires_at: Option<Timestamp>,
    pub key_id: String,
}

/// The token file `{ "payload": <base64 canonical payload JSON>, "sig": <base64> }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenFile {
    pub payload: String,
    pub sig: String,
}

/// Serializes the payload canonically and signs those bytes. The caller sets
/// `entitlement.key_id` to the id of `key`.
pub fn sign_entitlement(entitlement: &Entitlement, key: &SigningKey) -> Result<TokenFile, Error> {
    let payload = to_canonical_json(entitlement)?;
    Ok(TokenFile {
        sig: sign_bytes(&payload, key),
        payload: BASE64.encode(payload),
    })
}

/// Verifies the decoded payload bytes against the ring, then parses them, checks that the
/// payload's `key_id` names the key that signed it and that it has not expired at `now`.
/// Revocation needs the catalog: see [`crate::Catalog::is_revoked`].
pub fn verify_entitlement(
    token: &TokenFile,
    ring: &KeyRing,
    now: Timestamp,
) -> Result<Entitlement, Error> {
    let payload = BASE64.decode(token.payload.trim())?;
    let signed_with = verify_bytes(&payload, &token.sig, ring)?;
    let entitlement: Entitlement = serde_json::from_slice(&payload)?;
    if entitlement.key_id != signed_with {
        return Err(Error::KeyIdMismatch {
            claimed: entitlement.key_id,
            signed_with: signed_with.to_owned(),
        });
    }
    if let Some(expires_at) = entitlement.expires_at
        && now >= expires_at
    {
        return Err(Error::Expired(expires_at));
    }
    Ok(entitlement)
}
