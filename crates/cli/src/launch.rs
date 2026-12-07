//! `svalbard launch`: start an entry of the kit on this machine.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use svalbard_core::launch::{self, Launch, Request, display_command};
use svalbard_core::{catalog, sync};

/// Start an entry of the kit on this machine, offline. The first start of a runner unpacks
/// it into this machine's cache; the kit is only read.
#[derive(clap::Args)]
pub struct Args {
    /// The kit directory, usually the drive root.
    #[arg(long, default_value = ".")]
    kit: PathBuf,
    /// The entry to start, such as wikipedia-en.
    #[arg(value_name = "ENTRY")]
    entry: String,
    /// The runner to start it with, when its variant has several.
    #[arg(long, value_name = "ID")]
    runner: Option<String>,
    /// Print what would be unpacked and run, then stop.
    #[arg(long)]
    dry_run: bool,
    /// More arguments for the runner after `--`, such as the text to speak.
    #[arg(last = true, value_name = "ARGS")]
    extra: Vec<OsString>,
}

pub fn run(args: &Args) -> anyhow::Result<ExitCode> {
    let lock = sync::read_lock(&args.kit)?;
    let catalog = catalog::cached(&args.kit, lock.catalog.tier)
        .context("no verified catalog on the kit, run `svalbard sync` first")?
        .catalog;
    let host = launch::this_host()?;
    let request = Request {
        entry: &args.entry,
        runner: args.runner.as_deref(),
        host: &host,
    };
    let mut launch = launch::resolve(&args.kit, &lock, &catalog, &request, &launch::cache_dir()?)?;
    launch.command.extend(args.extra.iter().cloned());

    if args.dry_run {
        print(&launch);
        return Ok(ExitCode::SUCCESS);
    }
    if !launch.is_ready() {
        eprintln!(
            "Unpacking {} {} into {}",
            launch.runner,
            launch.runner_version,
            launch.dir.display()
        );
    }
    launch.prepare()?;
    let status = launch.run()?;
    // A process killed by a signal has no code.
    let code = status.code().unwrap_or(1);
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}

fn print(launch: &Launch) {
    let entry = match &launch.variant {
        Some(variant) => format!("{} {variant}", launch.entry),
        None => launch.entry.clone(),
    };
    println!("entry    {entry}");
    println!(
        "runner   {} {} for {}",
        launch.runner,
        launch.runner_version,
        launch.platform.as_str()
    );
    let state = if launch.is_ready() {
        "unpacked"
    } else {
        "not unpacked yet"
    };
    println!("dir      {} ({state})", launch.dir.display());
    for archive in &launch.archives {
        println!("unpack   {}", archive.display());
    }
    for (key, value) in &launch.env {
        println!("env      {key}={}", value.to_string_lossy());
    }
    for setup in &launch.setup {
        println!("setup    {}", display_command(setup));
    }
    println!("launch   {}", display_command(&launch.command));
}
