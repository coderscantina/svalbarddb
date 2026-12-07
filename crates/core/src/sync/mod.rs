//! `svalbard sync`: turn a planned lock into files on the kit. Downloads run in a bounded
//! pool with a per-host limit, resume from `.svalbard/partial/`, are hashed while streaming
//! and replace nothing until their sha256 matches. The lock is rewritten after each file.

mod download;
mod extras;
mod lock;

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use svalbard_schema::{Catalog, FileStatus, KitFile, Lock, LockedFile, Platform, Timestamp};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

pub(crate) use download::hex;
pub use extras::binary_path;
pub use lock::{LOCK_FILE, LockError, read_lock, write_lock};

use download::Job;

/// In-progress downloads, named by their sha256. Safe to delete.
pub const PARTIAL_DIR: &str = ".svalbard/partial";

#[derive(Debug, Clone)]
pub struct Options {
    /// Downloads running at once.
    pub jobs: usize,
    /// Downloads running at once from one host.
    pub jobs_per_host: usize,
    /// Extra attempts for a file after a network error or a hash mismatch.
    pub retries: u32,
    /// Wait before retry `n` is `n` times this.
    pub retry_delay: Duration,
    /// The running `svalbard` binary, copied to `bin/<platform>/`. `None` copies nothing.
    pub client_binary: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            jobs: 8,
            jobs_per_host: 4,
            retries: 3,
            retry_delay: Duration::from_millis(500),
            client_binary: None,
        }
    }
}

/// Progress, reported from the download tasks as it happens.
#[derive(Debug, Clone)]
pub enum Event {
    /// A download starts, from `resume_from` bytes of a partial file.
    Start {
        path: String,
        size: u64,
        resume_from: u64,
    },
    /// Bytes received, across all downloads.
    Bytes(u64),
    /// A file is in place and recorded as present in the lock.
    Done {
        path: String,
    },
    Retry {
        path: String,
        attempt: u32,
        error: String,
    },
    Failed {
        path: String,
        error: String,
    },
}

pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;

/// Why one file did not make it onto the kit. The rest of the sync goes on.
#[derive(Debug, Clone, thiserror::Error)]
pub enum FileError {
    #[error("not in the catalog with this sha256, plan again against the current catalog")]
    NotInCatalog,
    #[error("unsafe path in the lock")]
    UnsafePath,
    #[error("HTTP {0}")]
    Http(reqwest::StatusCode),
    #[error("{0}")]
    Network(String),
    #[error("sha256 mismatch: expected {expected}, got {actual}")]
    Hash { expected: String, actual: String },
    #[error("size mismatch: expected {expected} bytes, got {actual}")]
    Size { expected: u64, actual: u64 },
    #[error("{0}")]
    Io(String),
}

impl FileError {
    /// Network trouble, server errors and bad bytes may pass on another attempt. A 404 or
    /// a full disk will not.
    pub fn is_retryable(&self) -> bool {
        match self {
            FileError::Network(_) | FileError::Hash { .. } | FileError::Size { .. } => true,
            FileError::Http(status) => {
                status.is_server_error() || matches!(status.as_u16(), 206 | 408 | 416 | 429)
            }
            FileError::NotInCatalog | FileError::UnsafePath | FileError::Io(_) => false,
        }
    }
}

impl From<reqwest::Error> for FileError {
    fn from(error: reqwest::Error) -> Self {
        // reqwest hides the cause behind its own message, which is too vague to act on.
        let mut message = error.to_string();
        let mut source = std::error::Error::source(&error);
        while let Some(cause) = source {
            message = format!("{message}: {cause}");
            source = cause.source();
        }
        FileError::Network(message)
    }
}

impl From<std::io::Error> for FileError {
    fn from(error: std::io::Error) -> Self {
        FileError::Io(error.to_string())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error("the kit uses the {lock:?} catalog, this is the {catalog:?} catalog")]
    Tier {
        lock: svalbard_schema::Tier,
        catalog: svalbard_schema::Tier,
    },
    #[error(
        "the plan was made for catalog revision {lock}, the catalog is at {catalog}: plan again"
    )]
    Revision { lock: String, catalog: String },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("building the HTTP client: {0}")]
    Client(reqwest::Error),
}

#[derive(Debug, Default)]
pub struct Report {
    /// Downloaded in this run.
    pub downloaded: Vec<String>,
    /// Pending in the lock but already on the kit with the right sha256.
    pub found: Vec<String>,
    pub failed: Vec<(String, FileError)>,
    /// Kit platforms without a `svalbard` build in `bin/`.
    pub missing_binaries: Vec<Platform>,
}

/// Writes `plan` as the kit's lock. On a kit that already has one, the kit id and creation
/// time stay, planned files that are already present stay present, and present or kept
/// files the plan drops stay in the lock as `kept`: sync never forgets a file it put on the
/// kit, and only `svalbard prune` deletes it.
pub fn apply_plan(kit: &Path, mut plan: Lock) -> Result<Lock, SyncError> {
    let now = Timestamp::now();
    plan.updated_at = now;
    for file in &mut plan.files {
        file.status = FileStatus::Pending;
    }
    if let Some(old) = lock::read_existing(kit)? {
        plan.kit_id = old.kit_id;
        plan.created_at = old.created_at;
        let planned: HashMap<String, usize> = plan
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| (file.path.clone(), index))
            .collect();
        let mut keep = Vec::new();
        for old_file in old.files {
            if old_file.status == FileStatus::Pending {
                continue;
            }
            match planned.get(old_file.path.as_str()) {
                Some(&index) if plan.files[index].sha256 == old_file.sha256 => {
                    plan.files[index].status = FileStatus::Present;
                }
                Some(_) => {}
                None => keep.push(LockedFile {
                    status: FileStatus::Kept,
                    ..old_file
                }),
            }
        }
        plan.files.extend(keep);
    }
    write_lock(kit, &plan)?;
    Ok(plan)
}

/// Downloads every `pending` file of the kit's lock and records each one as `present` as
/// soon as it is in place. Then writes `LICENSES/`, `README.txt` and `bin/`.
pub async fn sync(
    kit: &Path,
    catalog: &Catalog,
    options: &Options,
    events: EventSink,
) -> Result<Report, SyncError> {
    let mut lock = read_lock(kit)?;
    if lock.catalog.tier != catalog.tier {
        return Err(SyncError::Tier {
            lock: lock.catalog.tier,
            catalog: catalog.tier,
        });
    }
    if lock.catalog.revision != catalog.revision {
        return Err(SyncError::Revision {
            lock: lock.catalog.revision.clone(),
            catalog: catalog.revision.clone(),
        });
    }

    let by_path: HashMap<String, KitFile<'_>> = catalog
        .kit_files()
        .map(|file| (file.path(), file))
        .collect();
    let mut report = Report::default();
    let mut jobs = Vec::new();
    for (index, file) in lock.files.iter().enumerate() {
        if file.status != FileStatus::Pending {
            continue;
        }
        if !is_safe_path(&file.path) {
            report
                .failed
                .push((file.path.clone(), FileError::UnsafePath));
            continue;
        }
        match by_path.get(&file.path) {
            Some(found) if found.file.sha256 == file.sha256 && found.file.size == file.size => {
                jobs.push((
                    index,
                    Job {
                        path: file.path.clone(),
                        url: found.file.url.clone(),
                        size: file.size,
                        sha256: file.sha256.clone(),
                    },
                ));
            }
            _ => report
                .failed
                .push((file.path.clone(), FileError::NotInCatalog)),
        }
    }

    // A file already in place, say from a sync that stopped before writing the lock,
    // needs no download.
    let mut queued = Vec::new();
    for (index, job) in jobs {
        let dest = kit.join(&job.path);
        let on_disk = std::fs::metadata(&dest).is_ok_and(|meta| meta.len() == job.size);
        let hash = if on_disk {
            download::sha256_file(&dest)
                .await
                .map_err(|source| SyncError::Io { path: dest, source })?
        } else {
            None
        };
        if hash.as_deref() == Some(job.sha256.as_str()) {
            lock.files[index].status = FileStatus::Present;
            report.found.push(job.path);
        } else {
            queued.push((index, job));
        }
    }
    if !report.found.is_empty() {
        lock.updated_at = Timestamp::now();
        write_lock(kit, &lock)?;
    }

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(SyncError::Client)?;
    let pool = Arc::new(Semaphore::new(options.jobs.max(1)));
    let mut hosts: HashMap<String, Arc<Semaphore>> = HashMap::new();
    let kit_dir: Arc<Path> = Arc::from(kit);
    let mut tasks = JoinSet::new();
    // Paths that hold the same file (a tool build shared across platforms, an archive two
    // runners use) download once, then copy: their partial files would share one name.
    let mut first_of: HashMap<String, usize> = HashMap::new();
    let mut copies = Vec::new();
    for (index, job) in queued {
        if let Some(&source) = first_of.get(&job.sha256) {
            copies.push((index, job.path, source));
            continue;
        }
        first_of.insert(job.sha256.clone(), index);
        let host = reqwest::Url::parse(&job.url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_default();
        let host = Arc::clone(
            hosts
                .entry(host)
                .or_insert_with(|| Arc::new(Semaphore::new(options.jobs_per_host.max(1)))),
        );
        let (pool, client, kit_dir, events) = (
            Arc::clone(&pool),
            client.clone(),
            Arc::clone(&kit_dir),
            Arc::clone(&events),
        );
        let (retries, retry_delay) = (options.retries, options.retry_delay);
        tasks.spawn(async move {
            // The host permit comes first so a task waiting on a busy host holds no pool slot.
            let _host = host.acquire_owned().await;
            let _slot = pool.acquire_owned().await;
            let result =
                download::download(&client, &kit_dir, &job, retries, retry_delay, &events).await;
            (index, job.path, result)
        });
    }

    let mut failed: HashMap<usize, FileError> = HashMap::new();
    while let Some(joined) = tasks.join_next().await {
        let (index, path, result) = joined.expect("download tasks do not panic");
        if let Err(error) = &result {
            failed.insert(index, error.clone());
        }
        match result {
            Ok(()) => {
                lock.files[index].status = FileStatus::Present;
                lock.updated_at = Timestamp::now();
                write_lock(kit, &lock)?;
                events(Event::Done { path: path.clone() });
                report.downloaded.push(path);
            }
            Err(error) => {
                events(Event::Failed {
                    path: path.clone(),
                    error: error.to_string(),
                });
                report.failed.push((path, error));
            }
        }
    }

    for (index, path, source) in copies {
        let result = match failed.get(&source) {
            Some(error) => Err(error.clone()),
            None => copy_file(&kit.join(&lock.files[source].path), &kit.join(&path))
                .map_err(|error| FileError::Io(error.to_string())),
        };
        match result {
            Ok(()) => {
                lock.files[index].status = FileStatus::Present;
                lock.updated_at = Timestamp::now();
                write_lock(kit, &lock)?;
                events(Event::Done { path: path.clone() });
                report.downloaded.push(path);
            }
            Err(error) => {
                events(Event::Failed {
                    path: path.clone(),
                    error: error.to_string(),
                });
                report.failed.push((path, error));
            }
        }
    }

    report.missing_binaries = extras::write(kit, &lock, catalog, options.client_binary.as_deref())
        .map_err(|(path, source)| SyncError::Io { path, source })?;
    Ok(report)
}

/// Copies through a temp file and a rename, so an interrupted copy never looks complete.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp_name = to.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);
    std::fs::copy(from, &tmp)?;
    std::fs::rename(&tmp, to)
}

/// A relative path of plain names, so a lock can never point outside the kit.
pub(crate) fn is_safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

/// Writes through a temp file next to `path` and a rename, so readers see the old or the
/// new content, never a mix.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_paths_stay_inside_the_kit() {
        assert!(is_safe_path("models/chat/x/q4/model.gguf"));
        assert!(!is_safe_path("../outside"));
        assert!(!is_safe_path("models/../../outside"));
        assert!(!is_safe_path("/etc/passwd"));
        assert!(!is_safe_path("models\\..\\x"));
        assert!(!is_safe_path(""));
    }
}
