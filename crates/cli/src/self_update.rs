//! The self-update step of `svalbard update`: replace the `svalbard` builds on the kit and on
//! the host from the signed release manifest, and hand over to the new build when the running
//! one was replaced.

// The update command starts calling this in the same milestone.
#![allow(dead_code)]

use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use svalbard_core::update::release::{self, Outcome, Place};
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
    client: &reqwest::Client,
    kit: &Path,
    lock: &Lock,
    release_url: &str,
) -> anyhow::Result<Step> {
    if std::env::var_os(SKIP_ENV).is_some() {
        return Ok(Step::Continue);
    }
    let release = match release::fetch(client, release_url).await {
        Ok(release) => release,
        Err(error) => {
            eprintln!("warning: skipped the svalbard update check: {error}");
            return Ok(Step::Continue);
        }
    };
    // Resolved before installing: once the running file is renamed, the OS may report the
    // renamed path as the current executable.
    let exe = std::env::current_exe().context("finding the running svalbard")?;
    let running = exe.canonicalize().unwrap_or_else(|_| exe.clone());

    let targets = release::targets(kit, &lock.client.platforms, &exe);
    if let Some((path, manager)) = &targets.managed_host {
        println!(
            "svalbard at {} is managed by {manager:?}: {}",
            path.display(),
            manager.advice()
        );
    }
    let version = release.version;
    let results = release::install(client, &release, &targets.list).await;

    let (mut installed, mut current, mut failed) = (0, 0, 0);
    let mut replaced_running = false;
    for result in &results {
        let path = result.target.path.display();
        let place = match result.target.place {
            Place::Kit => "kit",
            Place::Host => "host",
        };
        match &result.outcome {
            Outcome::Installed { .. } => {
                installed += 1;
                println!("updated  {place} {path} to svalbard {version}");
                replaced_running |= result
                    .target
                    .path
                    .canonicalize()
                    .is_ok_and(|path| path == running);
            }
            Outcome::Failed(error) => {
                failed += 1;
                println!("failed   {place} {path}: {error}");
            }
            Outcome::NoBuild => println!(
                "svalbard {version} has no build for {}",
                result.target.platform.as_str()
            ),
            Outcome::UpToDate | Outcome::NotNewer => current += 1,
        }
    }
    println!("svalbard {version}: {installed} updated, {current} current, {failed} failed");

    if !replaced_running {
        return Ok(Step::Continue);
    }
    let status = std::process::Command::new(&exe)
        .args(std::env::args_os().skip(1))
        .env(SKIP_ENV, "1")
        .status()
        .with_context(|| format!("starting the new svalbard at {}", exe.display()))?;
    let code = status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .map_or(ExitCode::FAILURE, ExitCode::from);
    Ok(Step::HandedOver(code))
}
