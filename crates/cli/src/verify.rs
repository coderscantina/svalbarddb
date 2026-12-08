//! `svalbard verify`: check every file of a kit against its lock, offline.

use std::path::PathBuf;

use anyhow::bail;
use svalbard_core::verify::{self, Corruption, Outcome};

use crate::format::bytes;

/// Rehash every file of a kit and report missing, corrupt and extra files. Needs no network.
#[derive(clap::Args)]
pub struct Args {
    /// The kit directory, usually the drive root.
    #[arg(long, default_value = ".")]
    kit: PathBuf,
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    let mut checked = 0u64;
    let report = verify::verify(&args.kit, |file, outcome| match outcome {
        Outcome::Ok => checked += file.size,
        Outcome::Pending => {}
        Outcome::Missing => println!("missing  {}", file.path),
        Outcome::Corrupt(corruption) => {
            println!("corrupt  {}: {}", file.path, describe(corruption))
        }
    })?;
    for path in &report.extra {
        println!("extra    {path}");
    }
    println!(
        "{} files ok ({}), {} missing, {} corrupt, {} pending, {} extra",
        report.ok,
        bytes(checked),
        report.missing.len(),
        report.corrupt.len(),
        report.pending.len(),
        report.extra.len(),
    );
    if !report.is_valid() {
        let marked = verify::mark_for_repair(&args.kit, &report)?;
        bail!(
            "the kit does not match its lock: {marked} files marked for repair, \
             run `svalbard sync` to download them again"
        );
    }
    Ok(())
}

fn describe(corruption: &Corruption) -> String {
    match corruption {
        Corruption::Size { expected, actual } => format!("{actual} bytes, expected {expected}"),
        Corruption::Hash { .. } => "sha256 does not match".to_owned(),
        Corruption::UnsafePath => "path points outside the kit".to_owned(),
        Corruption::Unreadable(error) => format!("unreadable: {error}"),
    }
}
