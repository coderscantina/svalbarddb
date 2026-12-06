//! `svalbard prune`: delete the files an update kept on the kit.

use std::path::PathBuf;

use svalbard_core::{sync, update};
use svalbard_schema::FileStatus;

use crate::format::bytes;

/// List kept files, which the catalog no longer plans for the kit, and with --yes delete them.
#[derive(clap::Args)]
pub struct Args {
    /// The kit directory, usually the drive root.
    #[arg(long, default_value = ".")]
    kit: PathBuf,
    /// Delete the kept files. Without it, prune only lists them.
    #[arg(long)]
    yes: bool,
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    let lock = sync::read_lock(&args.kit)?;
    let kept: Vec<_> = lock
        .files
        .iter()
        .filter(|file| file.status == FileStatus::Kept)
        .collect();
    if kept.is_empty() {
        println!("No kept files on the kit.");
        return Ok(());
    }
    for file in &kept {
        println!("  {}  {}", file.path, bytes(file.size));
    }
    let total: u64 = kept.iter().map(|file| file.size).sum();
    if !args.yes {
        println!(
            "{} kept files, {}. Pass --yes to delete them.",
            kept.len(),
            bytes(total)
        );
        return Ok(());
    }
    let removed = update::prune(&args.kit)?;
    let freed: u64 = removed.iter().map(|file| file.size).sum();
    println!("Deleted {} kept files, {}.", removed.len(), bytes(freed));
    Ok(())
}
