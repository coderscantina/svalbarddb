/// Every error the schema crate returns.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid base64: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("invalid Ed25519 key: expected 32 bytes")]
    InvalidKey,
    #[error("invalid signature encoding: expected 64 bytes")]
    InvalidSignature,
    #[error("no key in the key ring verifies this signature")]
    BadSignature,
    #[error("token names key {claimed:?} but was signed with key {signed_with:?}")]
    KeyIdMismatch {
        claimed: String,
        signed_with: String,
    },
    #[error("entitlement expired at {0}")]
    Expired(jiff::Timestamp),
    #[error("invalid license key: {0}")]
    InvalidLicenseKey(&'static str),
}
