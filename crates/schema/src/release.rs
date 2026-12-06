use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::catalog::Platform;
use crate::signing::{KeyRing, sign_bytes, to_canonical_json, verify_bytes};

/// The signed self-update manifest, published as `release.json` with a detached
/// `release.json.sig`. Unknown fields are ignored: old builds read this file to update
/// themselves, so it must stay readable for them when later releases add fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub schema: u32,
    /// Calver, such as `2026.12.1`.
    pub version: String,
    pub released_at: Timestamp,
    /// One build per platform.
    pub builds: Vec<ReleaseBuild>,
}

/// One platform's `svalbard` executable, served as the bare binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseBuild {
    pub platform: Platform,
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

impl ReleaseManifest {
    pub fn build(&self, platform: Platform) -> Option<&ReleaseBuild> {
        self.builds.iter().find(|build| build.platform == platform)
    }
}

/// Returns the bytes to publish as `release.json` and the base64 content of its `.sig` file.
pub fn sign_release(
    manifest: &ReleaseManifest,
    key: &ed25519_dalek::SigningKey,
) -> Result<(Vec<u8>, String), Error> {
    let json = to_canonical_json(manifest)?;
    let signature = sign_bytes(&json, key);
    Ok((json, signature))
}

/// Verifies the published manifest bytes first and parses them only when the signature holds.
pub fn verify_release(
    json: &[u8],
    signature: &str,
    ring: &KeyRing,
) -> Result<ReleaseManifest, Error> {
    verify_bytes(json, signature, ring)?;
    Ok(serde_json::from_slice(json)?)
}
