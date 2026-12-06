//! The `svalbard` command.

mod format;
mod host;
mod license;
mod plan;
mod sync;
mod tui;
mod verify;

use clap::{Parser, Subcommand};

/// Plan, fill and update an offline AI kit on a drive.
#[derive(Parser)]
#[command(name = "svalbard", version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    Host(host::Args),
    Sync(sync::Args),
    Verify(verify::Args),
    Activate(license::ActivateArgs),
    Deactivate(license::DeactivateArgs),
    Plan(plan::Args),
    Wizard(tui::Args),
}

fn main() -> anyhow::Result<()> {
    let Some(command) = Cli::parse().command else {
        return tui::run_bare();
    };
    match command {
        Command::Host(args) => host::run(&args),
        Command::Sync(args) => sync::run(&args),
        Command::Verify(args) => verify::run(&args),
        Command::Activate(args) => license::activate(&args),
        Command::Deactivate(args) => license::deactivate(&args),
        Command::Plan(args) => plan::run(&args),
        Command::Wizard(args) => tui::run(&args),
    }
}
