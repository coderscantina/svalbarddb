//! The `svalbard` command.

mod host;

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
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Host(args) => host::run(&args),
    }
}
