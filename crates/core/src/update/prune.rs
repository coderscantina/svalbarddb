//! `svalbard prune`: the explicit way to delete kept files.

use std::io::ErrorKind;
use std::path::Path;

use svalbard_schema::{FileStatus, LockedFile, Timestamp};

use super::UpdateError;
use crate::sync::{self, is_safe_path};

/// Deletes the kit's `kept` files, removes the directories that leaves empty up to the kit
/// root, and drops the files from the lock. Present and pending files and files outside the
/// lock stay. Returns the deleted files. A file that cannot be deleted stays in the lock.
pub fn prune(kit: &Path) -> Result<Vec<LockedFile>, UpdateError> {
    let mut lock = sync::read_lock(kit)?;
    let (kept, rest): (Vec<LockedFile>, Vec<LockedFile>) = lock
        .files
        .into_iter()
        .partition(|file| file.status == FileStatus::Kept);
    if let Some(file) = kept.iter().find(|file| !is_safe_path(&file.path)) {
        return Err(UpdateError::UnsafePath(file.path.clone()));
    }
    lock.files = rest;

    let mut removed = Vec::new();
    let mut failure = None;
    for file in kept {
        match remove(kit, &file.path) {
            Ok(()) => removed.push(file),
            Err(error) => {
                failure.get_or_insert(error);
                lock.files.push(file);
            }
        }
    }
    lock.updated_at = Timestamp::now();
    sync::write_lock(kit, &lock)?;
    failure.map_or(Ok(removed), Err)
}

/// Deletes one file, then its parent directories while they are empty.
fn remove(kit: &Path, path: &str) -> Result<(), UpdateError> {
    let full = kit.join(path);
    match std::fs::remove_file(&full) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(UpdateError::Io {
                path: full,
                source: error,
            });
        }
        _ => {}
    }
    let parents = Path::new(path)
        .ancestors()
        .skip(1)
        .filter(|dir| !dir.as_os_str().is_empty());
    for dir in parents {
        if std::fs::remove_dir(kit.join(dir)).is_err() {
            break;
        }
    }
    Ok(())
}
