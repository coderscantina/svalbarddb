//! The `svalbard` command.

mod format;
mod host;
mod launch;
mod license;
mod plan;
mod prune;
mod self_update;
mod sync;
mod tui;
mod update;
mod verify;

use std::process::ExitCode;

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
    Launch(launch::Args),
    Activate(license::ActivateArgs),
    Deactivate(license::DeactivateArgs),
    License(license::StatusArgs),
    Plan(plan::Args),
    Update(update::Args),
    Prune(prune::Args),
    Wizard(tui::Args),
}

fn main() -> anyhow::Result<ExitCode> {
    let Some(command) = Cli::parse().command else {
        return tui::run_bare().map(|()| ExitCode::SUCCESS);
    };
    let result = match command {
        Command::Host(args) => host::run(&args),
        Command::Sync(args) => sync::run(&args),
        Command::Verify(args) => verify::run(&args),
        Command::Activate(args) => license::activate(&args),
        Command::Deactivate(args) => license::deactivate(&args),
        Command::License(args) => license::status(&args),
        Command::Plan(args) => plan::run(&args),
        Command::Wizard(args) => tui::run(&args),
        // Update may hand over to a newer build and exit with its code.
        Command::Update(args) => return update::run(&args),
        Command::Prune(args) => prune::run(&args),
        // Launch exits with the started program's code.
        Command::Launch(args) => return launch::run(&args),
    };
    result.map(|()| ExitCode::SUCCESS)
}
