//! `svalbard sync`: download a plan onto a kit.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use svalbard_core::license::{self, DEFAULT_API_URL};
use svalbard_core::sync::{self, Event, EventSink, Options};
use svalbard_core::{catalog, update};
use svalbard_schema::{Catalog, FileStatus, Lock, Tier};

use crate::format::bytes;

/// Download a plan onto a kit, resuming where an earlier run stopped.
#[derive(clap::Args)]
pub struct Args {
    /// The kit directory, usually the drive root.
    #[arg(long, default_value = ".")]
    kit: PathBuf,
    /// A plan from `svalbard plan --json` to apply first.
    #[arg(long, value_name = "FILE")]
    plan: Option<PathBuf>,
    /// Signed catalog to download. Without it, the catalog cached on the kit is used, and a
    /// Pro kit whose cache does not match the plan asks the licensing API for it.
    #[arg(long, value_name = "URL")]
    catalog_url: Option<String>,
    /// Licensing API base URL.
    #[arg(long, value_name = "URL", default_value = DEFAULT_API_URL)]
    api: String,
    /// Downloads at once.
    #[arg(long, default_value_t = Options::default().jobs)]
    jobs: usize,
    /// Downloads at once from one host.
    #[arg(long, default_value_t = Options::default().jobs_per_host)]
    jobs_per_host: usize,
    /// Extra attempts per file after a network error or a sha256 mismatch.
    #[arg(long, default_value_t = Options::default().retries)]
    retries: u32,
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Runtime::new().context("starting the async runtime")?;
    runtime.block_on(run_async(args))
}

async fn run_async(args: &Args) -> anyhow::Result<()> {
    let kit = &args.kit;
    if let Some(path) = &args.plan {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let plan: Lock = serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not a plan in lock format", path.display()))?;
        std::fs::create_dir_all(kit).with_context(|| format!("creating {}", kit.display()))?;
        sync::apply_plan(kit, plan)?;
    }
    let lock = sync::read_lock(kit)?;

    let signed = match &args.catalog_url {
        Some(url) => {
            let signed = catalog::fetch(&reqwest_client()?, url).await?;
            catalog::store(kit, &signed)?;
            signed
        }
        None => match catalog::cached(kit, lock.catalog.tier) {
            Ok(cached) if cached.catalog.revision == lock.catalog.revision => cached,
            // The Pro catalog has no fixed URL, so get it the way `update` does. A matching
            // cache comes first: sync must not need the licensing API to resume.
            _ if lock.catalog.tier == Tier::Pro => {
                let config_dir = license::config_dir()?;
                let source = update::Source {
                    catalog_url: None,
                    api_url: &args.api,
                    config_dir: &config_dir,
                };
                let signed =
                    update::fetch_catalog(&reqwest_client()?, kit, Tier::Pro, &source).await?;
                catalog::store(kit, &signed)?;
                signed
            }
            cached => cached
                .context("no verified catalog on the kit, pass --catalog-url to download one")?,
        },
    };

    let options = Options {
        jobs: args.jobs,
        jobs_per_host: args.jobs_per_host,
        retries: args.retries,
        client_binary: std::env::current_exe().ok(),
        ..Options::default()
    };
    download(kit, &lock, &signed.catalog, &options).await
}

/// Downloads the pending files of `lock`, the kit's lock, printing progress, and reports
/// the result. Fails when any file failed.
pub(crate) async fn download(
    kit: &Path,
    lock: &Lock,
    catalog: &Catalog,
    options: &Options,
) -> anyhow::Result<()> {
    let pending: Vec<_> = lock
        .files
        .iter()
        .filter(|file| file.status == FileStatus::Pending)
        .collect();
    let total: u64 = pending.iter().map(|file| file.size).sum();
    println!("{} files to download, {}", pending.len(), bytes(total));

    let received = Arc::new(AtomicU64::new(0));
    let events: EventSink = {
        let received = Arc::clone(&received);
        Arc::new(move |event| match event {
            Event::Bytes(count) => {
                received.fetch_add(count, Ordering::Relaxed);
            }
            Event::Start {
                path, resume_from, ..
            } if resume_from > 0 => println!("resuming {path} at {}", bytes(resume_from)),
            Event::Start { .. } => {}
            Event::Done { path } => println!("done     {path}"),
            Event::Retry {
                path,
                attempt,
                error,
            } => println!("retry {attempt} {path}: {error}"),
            Event::Failed { path, error } => println!("failed   {path}: {error}"),
        })
    };
    let ticker = std::io::stderr().is_terminal().then(|| {
        let received = Arc::clone(&received);
        tokio::spawn(async move {
            let started = Instant::now();
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let got = received.load(Ordering::Relaxed);
                eprint!(
                    "\r{} of {}, {}/s   ",
                    bytes(got),
                    bytes(total),
                    bytes(rate(got, started.elapsed()))
                );
            }
        })
    });

    let started = Instant::now();
    let report = sync::sync(kit, catalog, options, events).await?;
    if let Some(ticker) = ticker {
        ticker.abort();
        eprintln!();
    }

    let got = received.load(Ordering::Relaxed);
    println!(
        "Downloaded {} files, {} in {:.1} s, {}/s",
        report.downloaded.len(),
        bytes(got),
        started.elapsed().as_secs_f64(),
        bytes(rate(got, started.elapsed())),
    );
    if !report.found.is_empty() {
        println!("{} files were already on the kit", report.found.len());
    }
    if !report.missing_binaries.is_empty() {
        let names: Vec<&str> = report.missing_binaries.iter().map(|p| p.as_str()).collect();
        println!(
            "No svalbard build in bin/ for {}. Run sync from a machine of that platform to add it.",
            names.join(", ")
        );
    }
    if !report.failed.is_empty() {
        for (path, error) in &report.failed {
            println!("failed   {path}: {error}");
        }
        bail!(
            "{} files failed. The rest of the kit is complete; run sync again to retry them",
            report.failed.len()
        );
    }
    Ok(())
}

pub(crate) fn reqwest_client() -> anyhow::Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
        .build()
        .context("building the HTTP client")
}

fn rate(bytes: u64, elapsed: Duration) -> u64 {
    (bytes as f64 / elapsed.as_secs_f64().max(0.001)) as u64
}
