//! Code form of the SvalbardDB contracts in `docs/contracts/`: catalog, kit layout,
//! entitlement and release manifest types, canonical JSON, Ed25519 signing and the license
//! key format.

mod catalog;
mod entitlement;
mod error;
mod kit;
mod license_key;
mod release;
mod signing;
mod strict;

pub use catalog::{
    Catalog, CatalogProfile, CatalogSource, Entry, FileRef, HardwareVariant, Platform,
    PlatformBuild, PlatformVariant, Slot, Status, Tier, Variants,
};
pub use entitlement::{Entitlement, Plan, TokenFile, sign_entitlement, verify_entitlement};
pub use error::Error;
pub use kit::{
    CatalogRef, ClientInfo, FileStatus, Gpu, HostProfile, KitFile, Lock, LockedFile, Selection,
    Storage, variant_dir,
};
pub use license_key::LicenseKey;
pub use release::{ReleaseBuild, ReleaseManifest, sign_release, verify_release};
pub use signing::{
    KeyRing, sign_bytes, sign_catalog, signing_key_from_base64, to_canonical_json, verify_bytes,
    verify_catalog, verifying_key_from_base64,
};

pub use ed25519_dalek::{SigningKey, VerifyingKey};
pub use jiff::Timestamp;
pub use strict::unknown_keys;
