//! `svalbard wizard`, and `svalbard` without arguments: a keyboard-driven ratatui wizard that
//! plans, syncs and verifies a kit, activates Pro and opens an existing kit.
//!
//! [`App`] is the state machine: it takes key events and core results and hands work to the
//! [`Worker`]. [`render`] draws an `App` and nothing else. [`run`] owns the terminal.

mod app;
mod kit;
mod license;
mod profiles;
mod review;
mod slots;
mod storage;
mod sync;
mod ui;
mod update;
mod worker;

#[cfg(test)]
mod tests;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{CommandFactory, Parser};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use svalbard_core::catalog::DEFAULT_CATALOG_URL;
use svalbard_core::license::DEFAULT_API_URL;
use svalbard_core::{host, license as core_license, storage as core_storage};

pub use app::{App, Config};
pub use ui::render;
pub use worker::Worker;

/// Open the wizard: pick host profiles and a drive, choose what goes on the kit, sync it.
#[derive(Parser)]
#[command(name = "svalbard wizard")]
pub struct Args {
    /// Signed catalog to plan from. Default: the free catalog, and after a Pro activation
    /// the Pro catalog the licensing API hands out.
    #[arg(long, value_name = "URL", env = "SVALBARD_CATALOG_URL")]
    catalog_url: Option<String>,
    /// Kit folder to start with. A folder with a svalbard.lock.json opens as an existing kit.
    #[arg(long, value_name = "DIR")]
    kit: Option<PathBuf>,
    /// Licensing API base URL.
    #[arg(long, value_name = "URL", default_value = DEFAULT_API_URL)]
    api: String,
}

/// `svalbard` without a subcommand: the wizard on a terminal, the usage otherwise.
pub fn run_bare() -> anyhow::Result<()> {
    if std::io::stdout().is_terminal() {
        return run(&Args::parse_from(["svalbard"]));
    }
    crate::Cli::command().print_help()?;
    std::process::exit(2);
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    let exe = std::env::current_exe().ok();
    let config = Config {
        catalog_url: args
            .catalog_url
            .clone()
            .unwrap_or_else(|| DEFAULT_CATALOG_URL.to_owned()),
        catalog_url_given: args.catalog_url.is_some(),
        api: args.api.clone(),
        kit: args.kit.clone(),
        config_dir: core_license::config_dir()?,
        detection: host::detect(),
        volumes: core_storage::volumes().unwrap_or_default(),
        client_build_bytes: exe
            .as_ref()
            .and_then(|exe| std::fs::metadata(exe).ok())
            .map_or(0, |meta| meta.len()),
        languages: crate::plan::default_languages(),
    };
    let worker = Worker::new(exe)?;
    let mut app = App::new(config);

    let mut terminal = ratatui::try_init().context("opening the terminal")?;
    let result = (|| -> anyhow::Result<()> {
        while !app.should_quit() {
            for task in app.take_tasks() {
                worker.start(task);
            }
            terminal.draw(|frame| render(&app, frame))?;
            if event::poll(Duration::from_millis(100))?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                app.handle_key(key);
            }
            while let Some(msg) = worker.try_recv() {
                app.handle_msg(msg);
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}
