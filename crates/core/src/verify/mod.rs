//! `svalbard verify`: rehash every file the lock records as on the kit, fully offline, and
//! report missing, corrupt and extra files.

use std::collections::HashSet;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use svalbard_schema::{FileStatus, LockedFile};

use crate::sync::{self, LockError, hex, is_safe_path};

/// What verify found for one file of the lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// Planned and not downloaded yet. Not an error.
    Pending,
    Missing,
    Corrupt(Corruption),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Corruption {
    Size { expected: u64, actual: u64 },
    Hash { expected: String, actual: String },
    UnsafePath,
    Unreadable(String),
}

#[derive(Debug, Default)]
pub struct Report {
    pub ok: usize,
    pub pending: Vec<String>,
    pub missing: Vec<String>,
    pub corrupt: Vec<(String, Corruption)>,
    /// Files on the kit that the lock does not list, outside the paths svalbard writes
    /// itself. Reported, never deleted.
    pub extra: Vec<String>,
}

impl Report {
    pub fn is_valid(&self) -> bool {
        self.missing.is_empty() && self.corrupt.is_empty()
    }
}

/// Kit-root names svalbard writes itself, outside the lock's `files`.
const MANAGED: &[&str] = &[
    sync::LOCK_FILE,
    "README.txt",
    "START.html",
    "start",
    "bin",
    "LICENSES",
    ".svalbard",
];

/// Folders operating systems put on drives.
const SYSTEM: &[&str] = &["System Volume Information", "$RECYCLE.BIN"];

const BUFFER: usize = 1 << 20;

/// Checks the kit against its lock, calling `on_file` after each file.
pub fn verify(
    kit: &Path,
    mut on_file: impl FnMut(&LockedFile, &Outcome),
) -> Result<Report, LockError> {
    let lock = sync::read_lock(kit)?;
    let mut report = Report::default();
    let mut buffer = vec![0; BUFFER];
    for file in &lock.files {
        let outcome = if file.status == FileStatus::Pending {
            Outcome::Pending
        } else if !is_safe_path(&file.path) {
            Outcome::Corrupt(Corruption::UnsafePath)
        } else {
            check(&kit.join(&file.path), file, &mut buffer)
        };
        on_file(file, &outcome);
        let path = file.path.clone();
        match outcome {
            Outcome::Ok => report.ok += 1,
            Outcome::Pending => report.pending.push(path),
            Outcome::Missing => report.missing.push(path),
            Outcome::Corrupt(corruption) => report.corrupt.push((path, corruption)),
        }
    }

    let listed: HashSet<&str> = lock.files.iter().map(|file| file.path.as_str()).collect();
    let mut found = Vec::new();
    walk(kit, kit, &mut found);
    report.extra = found
        .into_iter()
        .filter(|path| !listed.contains(path.as_str()))
        .collect();
    report.extra.sort();
    Ok(report)
}

/// Marks the missing and corrupt files of `report` as pending in the kit's lock, so the next
/// `svalbard sync` downloads them again. Only files the lock records as present are marked:
/// kept files may no longer be in the catalog, and an unsafe path is never downloaded.
/// Returns how many files it marked.
pub fn mark_for_repair(kit: &Path, report: &Report) -> Result<usize, LockError> {
    let bad: HashSet<&str> = report
        .missing
        .iter()
        .map(String::as_str)
        .chain(
            report
                .corrupt
                .iter()
                .filter(|(_, corruption)| *corruption != Corruption::UnsafePath)
                .map(|(path, _)| path.as_str()),
        )
        .collect();
    let mut lock = sync::read_lock(kit)?;
    let mut marked = 0;
    for file in &mut lock.files {
        if file.status == FileStatus::Present && bad.contains(file.path.as_str()) {
            file.status = FileStatus::Pending;
            marked += 1;
        }
    }
    if marked > 0 {
        sync::write_lock(kit, &lock)?;
    }
    Ok(marked)
}

fn check(path: &Path, file: &LockedFile, buffer: &mut [u8]) -> Outcome {
    let mut handle = match std::fs::File::open(path) {
        Ok(handle) => handle,
        Err(error) if error.kind() == ErrorKind::NotFound => return Outcome::Missing,
        Err(error) => return Outcome::Corrupt(Corruption::Unreadable(error.to_string())),
    };
    let size = handle.metadata().map(|meta| meta.len()).unwrap_or(0);
    if size != file.size {
        return Outcome::Corrupt(Corruption::Size {
            expected: file.size,
            actual: size,
        });
    }
    let mut hasher = Sha256::new();
    loop {
        match handle.read(buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Outcome::Corrupt(Corruption::Unreadable(error.to_string())),
        }
    }
    let actual = hex(&hasher.finalize());
    if actual == file.sha256 {
        Outcome::Ok
    } else {
        Outcome::Corrupt(Corruption::Hash {
            expected: file.sha256.clone(),
            actual,
        })
    }
}

/// Collects kit-relative paths of regular files, skipping managed paths at the root and
/// hidden or system entries anywhere (`.DS_Store`, `._` files, `.Trashes`).
fn walk(kit: &Path, dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || SYSTEM.contains(&name.as_ref()) {
            continue;
        }
        if dir == kit && MANAGED.contains(&name.as_ref()) {
            continue;
        }
        let path: PathBuf = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => walk(kit, &path, found),
            Ok(kind) if kind.is_file() => {
                if let Ok(relative) = path.strip_prefix(kit) {
                    let parts: Vec<String> = relative
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy().into_owned())
                        .collect();
                    found.push(parts.join("/"));
                }
            }
            _ => {}
        }
    }
}
