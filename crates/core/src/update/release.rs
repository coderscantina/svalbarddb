//! Self-update: fetch and verify the signed release manifest (`docs/contracts/release.md`)
//! and replace the `svalbard` builds on the kit and on the host.

/// The latest release's manifest. Its signature is at the same URL plus `.sig`.
pub const DEFAULT_RELEASE_URL: &str = "https://releases.svalbarddb.com/release.json";
