//! `svalbard update`: bring a kit to the newest catalog without deleting anything on it.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use svalbard_core::license::{self, Access, DEFAULT_API_URL};
use svalbard_core::sync::{self, Options};
use svalbard_core::update::release::DEFAULT_RELEASE_URL;
use svalbard_core::update::{self, Diff, Source};
use svalbard_core::{catalog, host, trust};
use svalbard_schema::{LockedFile, Tier, Timestamp};

use crate::format::bytes;
use crate::self_update::{self, Step};
use crate::sync::{download, reqwest_client};

/// Update a kit from the newest signed catalog: show what changes, then download only the
/// difference. Files the catalog drops stay on the kit until `svalbard prune`.
#[derive(clap::Args)]
pub struct Args {
    /// The kit directory, usually the drive root.
    #[arg(long, default_value = ".")]
    kit: PathBuf,
    /// Signed catalog to update from, its signature at the same URL plus `.sig`. Default:
    /// the free catalog, or for a Pro kit the URL the licensing API hands out.
    #[arg(long, value_name = "URL")]
    catalog_url: Option<String>,
    /// Licensing API base URL.
    #[arg(long, value_name = "URL", default_value = DEFAULT_API_URL)]
    api: String,
    /// Signed release manifest for updating svalbard itself.
    #[arg(long, value_name = "URL", default_value = DEFAULT_RELEASE_URL)]
    release_url: String,
    /// Show what would change and stop.
    #[arg(long)]
    dry_run: bool,
}

/// Exits with the code of the newer build when the self-update handed over to one.
pub fn run(args: &Args) -> anyhow::Result<ExitCode> {
    let runtime = tokio::runtime::Runtime::new().context("starting the async runtime")?;
    runtime.block_on(run_async(args))
}

async fn run_async(args: &Args) -> anyhow::Result<ExitCode> {
    let kit = &args.kit;
    let lock = sync::read_lock(kit)?;
    let client = reqwest_client()?;
    let config_dir = license::config_dir()?;
    let source = Source {
        catalog_url: args.catalog_url.as_deref(),
        api_url: &args.api,
        config_dir: &config_dir,
    };
    let signed = update::fetch_catalog(&client, kit, lock.catalog.tier, &source).await?;

    if let Step::HandedOver(code) = self_update::run(&client, kit, &lock, &args.release_url).await?
    {
        return Ok(code);
    }
    update::check_minimum_client(&signed.catalog)?;

    let pro = match lock.catalog.tier {
        Tier::Free => false,
        Tier::Pro => {
            let access = license::access(
                &config_dir,
                Some(kit),
                &trust::key_ring(),
                Some(&signed.catalog),
                Timestamp::now(),
            )?;
            if matches!(access, Access::Revoked(_)) {
                println!(
                    "This Pro license is revoked. Pro entries stay on the kit but no longer update."
                );
            }
            matches!(access, Access::Pro(_))
        }
    };
    let current_exe = std::env::current_exe().ok();
    let build_bytes = current_exe
        .as_ref()
        .and_then(|path| std::fs::metadata(path).ok())
        .map_or(0, |meta| meta.len());
    let diff = update::diff(&lock, &signed.catalog, pro, build_bytes);
    print_diff(&diff);
    if args.dry_run {
        return Ok(ExitCode::SUCCESS);
    }

    catalog::store(kit, &signed)?;
    let lock = update::apply(kit, &diff)?;
    // Copy the running build only onto a kit without one for this platform, so an older
    // build never replaces a newer one there.
    let kit_has_build = host::platform(std::env::consts::OS, std::env::consts::ARCH)
        .is_some_and(|platform| kit.join(sync::binary_path(platform)).is_file());
    let options = Options {
        client_binary: current_exe.filter(|_| !kit_has_build),
        ..Options::default()
    };
    download(kit, &lock, &signed.catalog, &options).await?;
    println!("The kit is at catalog {}.", diff.to_revision);
    Ok(ExitCode::SUCCESS)
}

fn print_diff(diff: &Diff) {
    println!("Catalog {} -> {}", diff.from_revision, diff.to_revision);
    let plain = |files: &[LockedFile]| -> Vec<(LockedFile, String)> {
        files
            .iter()
            .map(|file| (file.clone(), String::new()))
            .collect()
    };
    let kept: Vec<(LockedFile, String)> = diff
        .kept
        .iter()
        .map(|kept| (kept.file.clone(), format!(", {}", kept.reason)))
        .collect();
    group("Added", &plain(&diff.added));
    group("Changed", &plain(&diff.changed));
    group("Kept", &kept);
    group("Unchanged", &plain(&diff.unchanged));
    println!(
        "To download: {} files, {}",
        diff.added.len() + diff.changed.len(),
        bytes(diff.download_bytes())
    );
}

/// A heading with the count and size, then one line per file with an optional note.
fn group(title: &str, rows: &[(LockedFile, String)]) {
    let total: u64 = rows.iter().map(|(file, _)| file.size).sum();
    println!("{title}: {} files, {}", rows.len(), bytes(total));
    for (file, note) in rows {
        println!("  {}  {}{note}", file.path, bytes(file.size));
    }
}
