//! Local fixture catalog and HTTP server. Later milestones test planning, sync, update and
//! licensing against [`FixtureServer`] instead of the internet.

mod compile;
mod licensing;
mod server;

use std::path::PathBuf;

use svalbard_schema::{KeyRing, SigningKey, VerifyingKey};

pub use compile::{Outputs, build, diff, write};
pub use licensing::DEVICE_LIMIT;
pub use server::{Fault, FixtureServer};

/// Base URL the committed catalogs point at. `serve --port 8765` serves them unchanged.
pub const COMMITTED_BASE: &str = "http://127.0.0.1:8765";

/// Key id of the test key pair in `fixtures/keys/`.
pub const TEST_KEY_ID: &str = "test-1";

/// A valid test license key that is not revoked.
pub const VALID_TEST_KEY: &str = "SVAL-VA1D-TEST-0007";

/// A valid test license key whose hash is in the fixture catalog's `revoked_licenses`.
pub const REVOKED_TEST_KEY: &str = "SVAL-REV0-KEDT-ESTP";

const TEST_SIGNING_KEY: &str = include_str!("../../keys/test-signing.key");
const TEST_VERIFYING_KEY: &str = include_str!("../../keys/test-signing.pub");

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Toml {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error(transparent)]
    TomlWrite(#[from] toml::ser::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Schema(#[from] svalbard_schema::Error),
    #[error("fixture server: {0}")]
    Server(std::io::Error),
    #[error("{0}")]
    Invalid(String),
}

/// The `fixtures/` directory of this repo.
pub fn fixtures_dir() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dir.pop();
    dir
}

/// The test-only signing key. Never use it for anything published.
pub fn test_signing_key() -> Result<SigningKey, Error> {
    Ok(svalbard_schema::signing_key_from_base64(TEST_SIGNING_KEY)?)
}

pub fn test_verifying_key() -> Result<VerifyingKey, Error> {
    Ok(svalbard_schema::verifying_key_from_base64(
        TEST_VERIFYING_KEY,
    )?)
}

/// A key ring holding only the test public key under [`TEST_KEY_ID`].
pub fn test_key_ring() -> Result<KeyRing, Error> {
    let mut ring = KeyRing::new();
    ring.insert(TEST_KEY_ID, test_verifying_key()?);
    Ok(ring)
}
