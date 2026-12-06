//! The `svalbard` command.

mod format;
mod host;
mod sync;
mod verify;

use clap::{Parser, Subcommand};

/// Plan, fill and update an offline AI kit on a drive.
#[derive(Parser)]
#[command(name = "svalbard", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Host(host::Args),
    Sync(sync::Args),
    Verify(verify::Args),
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Host(args) => host::run(&args),
        Command::Sync(args) => sync::run(&args),
        Command::Verify(args) => verify::run(&args),
    }
}
