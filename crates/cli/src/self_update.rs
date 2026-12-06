//! The self-update step of `svalbard update`: replace the `svalbard` builds on the kit and on
//! the host from the signed release manifest, and hand over to the new build when the running
//! one was replaced.

// The update command starts calling this in the same milestone.
#![allow(dead_code)]

use std::path::Path;
use std::process::ExitCode;

use svalbard_schema::Lock;

/// Set on the build `run` starts after replacing the running one, so it skips this step.
pub const SKIP_ENV: &str = "SVALBARD_SKIP_SELF_UPDATE";

/// What the update command does after the self-update step.
#[derive(Debug)]
pub enum Step {
    /// Go on with this process: nothing newer was installed for the running platform, the
    /// check failed with a warning printed, or [`SKIP_ENV`] is set.
    Continue,
    /// A newer build replaced the running one and ran the rest of the update with the same
    /// arguments. Exit with its code.
    HandedOver(ExitCode),
}

/// Checks `release_url` and updates the builds in the kit's `bin/` for every platform of
/// `lock` and the host binary. Failing to reach or verify the manifest is a printed warning,
/// not an error: the kit update goes on with the running build.
pub async fn run(
    _client: &reqwest::Client,
    _kit: &Path,
    _lock: &Lock,
    _release_url: &str,
) -> anyhow::Result<Step> {
    // Filled in by the self-update task of milestone 05.
    Ok(Step::Continue)
}
