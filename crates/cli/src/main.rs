//! The `svalbard` command.

mod format;
mod host;
mod license;
mod plan;
mod self_update;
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
    Activate(license::ActivateArgs),
    Deactivate(license::DeactivateArgs),
    Plan(plan::Args),
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Host(args) => host::run(&args),
        Command::Sync(args) => sync::run(&args),
        Command::Verify(args) => verify::run(&args),
        Command::Activate(args) => license::activate(&args),
        Command::Deactivate(args) => license::deactivate(&args),
        Command::Plan(args) => plan::run(&args),
    }
}
