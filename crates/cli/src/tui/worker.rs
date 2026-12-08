//! Runs the slow core calls (network, sync, verify) off the UI thread and reports back as
//! [`Msg`]s. Dropping the worker abandons running work: a cut sync resumes on the next run.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use anyhow::Context;
use svalbard_core::catalog::{self, Signed};
use svalbard_core::license::{self, Access, Api};
use svalbard_core::sync::{self as core_sync, Event, EventSink, Options, Report};
use svalbard_core::update::{self, Diff, Source};
use svalbard_core::{host, trust, verify};
use svalbard_schema::{FileStatus, LicenseKey, Lock, Tier, Timestamp};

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
    /// The Pro catalog, which the licensing API hands out a URL for.
    FetchProCatalog {
        api: String,
        config_dir: PathBuf,
        /// A folder that may hold the entitlement too.
        kit: PathBuf,
    },
    /// What the newest catalog changes on the kit that `lock` describes.
    CheckUpdate(Box<UpdateRequest>),
    /// Stores the catalog, applies the diff's lock, then downloads and verifies as `Sync`.
    ApplyUpdate {
        kit: PathBuf,
        diff: Box<Diff>,
        catalog: Signed,
    },
}

pub struct UpdateRequest {
    pub lock: Lock,
    pub kit: PathBuf,
    /// The `--catalog-url` the user passed, if any.
    pub catalog_url: Option<String>,
    pub api: String,
    pub config_dir: PathBuf,
    pub client_build_bytes: u64,
}

/// The newest catalog and what it changes on a kit.
#[derive(Clone)]
pub struct Checked {
    pub signed: Signed,
    pub diff: Diff,
    /// The Pro license is revoked: Pro entries stay but no longer update.
    pub revoked: bool,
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
    ProCatalog(Result<Signed, String>),
    Update(Result<Box<Checked>, String>),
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
                        .map_err(|error| super::license::error_text(&key, &api, error));
                    let _ = tx.send(Msg::Activated(result));
                });
            }
            Task::Sync { kit, plan, catalog } => {
                let options = Options {
                    client_binary: self.client_binary.clone(),
                    ..Options::default()
                };
                let prepare = move |kit: &Path, signed: &Signed| -> anyhow::Result<()> {
                    if let Some(plan) = plan {
                        std::fs::create_dir_all(kit)
                            .with_context(|| format!("creating {}", kit.display()))?;
                        core_sync::apply_plan(kit, *plan)?;
                        catalog::store(kit, signed)?;
                    }
                    Ok(())
                };
                runtime.spawn(sync(tx, kit, prepare, catalog, options));
            }
            Task::ApplyUpdate { kit, diff, catalog } => {
                // As `svalbard update`: copy this build only onto a kit without one for this
                // platform, so an older build never replaces a newer one there.
                let kit_has_build = host::platform(std::env::consts::OS, std::env::consts::ARCH)
                    .is_some_and(|platform| kit.join(core_sync::binary_path(platform)).is_file());
                let options = Options {
                    client_binary: self.client_binary.clone().filter(|_| !kit_has_build),
                    ..Options::default()
                };
                let prepare = move |kit: &Path, signed: &Signed| -> anyhow::Result<()> {
                    catalog::store(kit, signed)?;
                    update::apply(kit, &diff)?;
                    Ok(())
                };
                runtime.spawn(sync(tx, kit, prepare, catalog, options));
            }
            Task::FetchProCatalog {
                api,
                config_dir,
                kit,
            } => {
                runtime.spawn(async move {
                    let result = async {
                        let source = Source {
                            catalog_url: None,
                            api_url: &api,
                            config_dir: &config_dir,
                        };
                        Ok(
                            update::fetch_catalog(&http_client()?, &kit, Tier::Pro, &source)
                                .await?,
                        )
                    }
                    .await
                    .map_err(|error: anyhow::Error| format!("{error:#}"));
                    let _ = tx.send(Msg::ProCatalog(result));
                });
            }
            Task::CheckUpdate(request) => {
                runtime.spawn(async move {
                    let result = check_update(*request)
                        .await
                        .map_err(|error| format!("{error:#}"));
                    let _ = tx.send(Msg::Update(result));
                });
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

/// Runs `prepare` to write the kit's new lock and catalog, then downloads and verifies.
async fn sync(
    tx: Sender<Msg>,
    kit: PathBuf,
    prepare: impl FnOnce(&Path, &Signed) -> anyhow::Result<()>,
    signed: Signed,
    options: Options,
) {
    let prepared = (|| -> anyhow::Result<Lock> {
        prepare(&kit, &signed)?;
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

/// The steps of `svalbard update` up to the diff, which it prints before changing anything.
async fn check_update(request: UpdateRequest) -> anyhow::Result<Box<Checked>> {
    let UpdateRequest {
        lock,
        kit,
        catalog_url,
        api,
        config_dir,
        client_build_bytes,
    } = request;
    let tier = lock.catalog.tier;
    let source = Source {
        catalog_url: catalog_url.as_deref(),
        api_url: &api,
        config_dir: &config_dir,
    };
    let signed = update::fetch_catalog(&http_client()?, &kit, tier, &source).await?;
    update::check_minimum_client(&signed.catalog).map_err(|error| {
        anyhow::anyhow!("{error}. Run `svalbard update`, which also updates svalbard itself")
    })?;
    let access = match tier {
        Tier::Free => None,
        Tier::Pro => Some(license::access(
            &config_dir,
            Some(&kit),
            &trust::key_ring(),
            Some(&signed.catalog),
            Timestamp::now(),
        )?),
    };
    let pro = matches!(access, Some(Access::Pro(_)));
    let revoked = matches!(access, Some(Access::Revoked(_)));
    let diff = update::diff(&lock, &signed.catalog, pro, client_build_bytes);
    Ok(Box::new(Checked {
        signed,
        diff,
        revoked,
    }))
}

/// Verifies the kit and marks missing and corrupt files for repair, so a sync fixes them.
fn verify_kit(kit: &Path) -> Result<verify::Report, String> {
    let report = verify::verify(kit, |_, _| {}).map_err(|error| error.to_string())?;
    if !report.is_valid() {
        verify::mark_for_repair(kit, &report).map_err(|error| error.to_string())?;
    }
    Ok(report)
}

fn http_client() -> anyhow::Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
        .build()
        .context("building the HTTP client")
}
