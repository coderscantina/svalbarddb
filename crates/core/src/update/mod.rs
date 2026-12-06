//! `svalbard update`: re-resolve a kit's selection against a newer catalog, apply the
//! difference with the sync engine, and update the `svalbard` builds from the signed release
//! manifest.

pub mod release;
mod version;

pub use version::{Version, VersionError};
