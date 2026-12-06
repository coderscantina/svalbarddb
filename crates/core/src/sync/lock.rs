//! Reading and atomically writing `svalbard.lock.json`.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use svalbard_schema::Lock;

use super::write_atomic;

pub const LOCK_FILE: &str = "svalbard.lock.json";

/// Lock versions this build reads.
const LOCK_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum LockError {
    #[error("{0} has no svalbard.lock.json, run `svalbard sync --plan <file>` first")]
    Missing(PathBuf),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{path}: lock version {version} is newer than this svalbard, update it first")]
    Version { path: PathBuf, version: u32 },
}

/// The kit's lock.
pub fn read_lock(kit: &Path) -> Result<Lock, LockError> {
    read_existing(kit)?.ok_or_else(|| LockError::Missing(kit.to_owned()))
}

pub(crate) fn read_existing(kit: &Path) -> Result<Option<Lock>, LockError> {
    let path = kit.join(LOCK_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(LockError::Io { path, source }),
    };
    let lock: Lock = serde_json::from_slice(&bytes).map_err(|source| LockError::Parse {
        path: path.clone(),
        source,
    })?;
    if lock.lock_version > LOCK_VERSION {
        return Err(LockError::Version {
            path,
            version: lock.lock_version,
        });
    }
    Ok(Some(lock))
}

/// Writes the lock through a temp file and a rename.
pub fn write_lock(kit: &Path, lock: &Lock) -> Result<(), LockError> {
    let path = kit.join(LOCK_FILE);
    let mut bytes = serde_json::to_vec_pretty(lock).map_err(|source| LockError::Parse {
        path: path.clone(),
        source,
    })?;
    bytes.push(b'\n');
    write_atomic(&path, &bytes).map_err(|source| LockError::Io { path, source })
}
