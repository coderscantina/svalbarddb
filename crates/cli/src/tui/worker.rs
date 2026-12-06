//! Runs the slow core calls (network, sync, verify) off the UI thread and reports back as
//! [`Msg`]s. Dropping the worker abandons running work: a cut sync resumes on the next run.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use anyhow::Context;
use svalbard_core::catalog::{self, Signed};
use svalbard_core::license::{self, Api};
use svalbard_core::sync::{self as core_sync, Event, EventSink, Options, Report};
use svalbard_core::{trust, verify};
use svalbard_schema::{FileStatus, LicenseKey, Lock, Timestamp};

/// Work the [`App`](super::App) asks for.
pub enum Task {
    FetchCatalog {
        url: String,
    },
    Activate {
        api: String,
        config_dir: PathBuf,
        kit: Option<PathBuf>,
        key: LicenseKey,
        label: String,
    },
    /// Applies `plan` as the kit's lock and stores the catalog when given, downloads every
    /// pending file and verifies the kit.
    Sync {
        kit: PathBuf,
        plan: Option<Box<Lock>>,
        catalog: Signed,
    },
    Verify {
        kit: PathBuf,
    },
}

/// Results, in the order they happen.
pub enum Msg {
    Catalog(Result<Signed, String>),
    /// The device label, or the error worded for the user.
    Activated(Result<String, String>),
    SyncStarted {
        files: usize,
        bytes: u64,
    },
    Sync(Event),
    Synced(Result<Report, String>),
    Verified(Result<verify::Report, String>),
}

pub struct Worker {
    runtime: Option<tokio::runtime::Runtime>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    client_binary: Option<PathBuf>,
}

impl Worker {
    /// `client_binary` is copied to the kit's `bin/` on sync, as `svalbard sync` does.
    pub fn new(client_binary: Option<PathBuf>) -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Runtime::new().context("starting the async runtime")?;
        let (tx, rx) = channel();
        Ok(Self {
            runtime: Some(runtime),
            tx,
            rx,
            client_binary,
        })
    }

    pub fn start(&self, task: Task) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        let tx = self.tx.clone();
        match task {
            Task::FetchCatalog { url } => {
                runtime.spawn(async move {
                    let result = match http_client() {
                        Ok(client) => catalog::fetch(&client, &url)
                            .await
                            .map_err(|error| error.to_string()),
                        Err(error) => Err(format!("{error:#}")),
                    };
                    let _ = tx.send(Msg::Catalog(result));
                });
            }
            Task::Activate {
                api,
                config_dir,
                kit,
                key,
                label,
            } => {
                runtime.spawn_blocking(move || {
                    let result = Api::new(&api)
                        .and_then(|api| {
                            license::activate(
                                &api,
                                &config_dir,
                                kit.as_deref(),
                                &key,
                                &label,
                                &trust::key_ring(),
                                Timestamp::now(),
                            )
                        })
                        .map(|entitlement| entitlement.device_label)
                        .map_err(|error| super::license::error_text(&key, error));
                    let _ = tx.send(Msg::Activated(result));
                });
            }
            Task::Sync { kit, plan, catalog } => {
                let options = Options {
                    client_binary: self.client_binary.clone(),
                    ..Options::default()
                };
                runtime.spawn(sync(tx, kit, plan, catalog, options));
            }
            Task::Verify { kit } => {
                runtime.spawn_blocking(move || {
                    let _ = tx.send(Msg::Verified(verify_kit(&kit)));
                });
            }
        }
    }

    pub fn try_recv(&self) -> Option<Msg> {
        self.rx.try_recv().ok()
    }

    #[cfg(test)]
    pub fn recv_timeout(&self, timeout: Duration) -> Option<Msg> {
        self.rx.recv_timeout(timeout).ok()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

async fn sync(
    tx: Sender<Msg>,
    kit: PathBuf,
    plan: Option<Box<Lock>>,
    signed: Signed,
    options: Options,
) {
    let prepared = (|| -> anyhow::Result<Lock> {
        if let Some(plan) = plan {
            std::fs::create_dir_all(&kit).with_context(|| format!("creating {}", kit.display()))?;
            core_sync::apply_plan(&kit, *plan)?;
            catalog::store(&kit, &signed)?;
        }
        Ok(core_sync::read_lock(&kit)?)
    })();
    let lock = match prepared {
        Ok(lock) => lock,
        Err(error) => {
            let _ = tx.send(Msg::Synced(Err(format!("{error:#}"))));
            return;
        }
    };
    let pending = lock
        .files
        .iter()
        .filter(|file| file.status == FileStatus::Pending);
    let _ = tx.send(Msg::SyncStarted {
        files: pending.clone().count(),
        bytes: pending.map(|file| file.size).sum(),
    });

    let events: EventSink = {
        let tx = tx.clone();
        Arc::new(move |event| {
            let _ = tx.send(Msg::Sync(event));
        })
    };
    let result = core_sync::sync(&kit, &signed.catalog, &options, events).await;
    let synced = result.is_ok();
    let _ = tx.send(Msg::Synced(result.map_err(|error| error.to_string())));
    if synced {
        let report = tokio::task::spawn_blocking(move || verify_kit(&kit))
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
        let _ = tx.send(Msg::Verified(report));
    }
}

fn verify_kit(kit: &Path) -> Result<verify::Report, String> {
    verify::verify(kit, |_, _| {}).map_err(|error| error.to_string())
}

fn http_client() -> anyhow::Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
        .build()
        .context("building the HTTP client")
}
