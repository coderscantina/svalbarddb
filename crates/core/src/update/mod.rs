//! `svalbard update`: re-resolve a kit's selection against a newer catalog, apply the
//! difference with the sync engine, and update the `svalbard` builds from the signed release
//! manifest.
//!
//! The steps are separate so a UI can show the [`Diff`] before anything changes:
//! [`fetch_catalog`], [`check_minimum_client`], [`diff`], then [`apply`] and
//! [`crate::sync::sync`]. [`prune`] is the only way kept files leave the kit.

mod prune;
pub mod release;
mod source;
mod version;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use svalbard_schema::{
    Catalog, FileStatus, Lock, LockedFile, Platform, Status, Storage, Tier, Timestamp,
};

use crate::catalog::CatalogError;
use crate::license;
use crate::plan::{self, Input};
use crate::sync::{self, LockError, SyncError};

pub use prune::prune;
pub use source::{Source, fetch_catalog};
pub use version::{Version, VersionError};

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    License(#[from] license::Error),
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error(
        "this is a Pro kit, but neither this machine nor the kit holds an entitlement: run `svalbard activate <key> --kit <dir>`"
    )]
    NoEntitlement,
    #[error(
        "this Pro license is revoked, so the kit does not update. It stays as it is and keeps working offline"
    )]
    Revoked,
    #[error("the kit uses the {lock:?} catalog, the downloaded one is the {catalog:?} catalog")]
    Tier { lock: Tier, catalog: Tier },
    #[error(
        "catalog {revision} needs svalbard {required} or newer, this is {running}. Nothing on the kit changed"
    )]
    ClientTooOld {
        revision: String,
        required: Version,
        running: Version,
    },
    #[error("the catalog's minimum_client: {0}")]
    MinimumClient(#[from] VersionError),
    #[error("unsafe path in the lock: {0}")]
    UnsafePath(String),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// Refuses a catalog that needs a newer `svalbard` than this build. Run it after the
/// self-update step, which may have replaced this build.
pub fn check_minimum_client(catalog: &Catalog) -> Result<(), UpdateError> {
    let required: Version = catalog.minimum_client.parse()?;
    let running = Version::running();
    if required > running {
        return Err(UpdateError::ClientTooOld {
            revision: catalog.revision.clone(),
            required,
            running,
        });
    }
    Ok(())
}

/// What an update changes on a kit, and the lock that does it.
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    pub from_revision: String,
    pub to_revision: String,
    /// The new lock for [`apply`], every planned file `pending`.
    pub lock: Lock,
    /// Planned files that are not on the kit yet, including ones an earlier sync left
    /// pending.
    pub added: Vec<LockedFile>,
    /// Files on the kit whose path is planned with a new sha256. The new version replaces
    /// the old one once it is downloaded and verified.
    pub changed: Vec<LockedFile>,
    /// Files on the kit the new plan drops. They stay until `svalbard prune`.
    pub kept: Vec<Kept>,
    /// Files on the kit the new plan keeps as they are.
    pub unchanged: Vec<LockedFile>,
}

impl Diff {
    /// Bytes the update downloads: the added and changed files.
    pub fn download_bytes(&self) -> u64 {
        self.added
            .iter()
            .chain(&self.changed)
            .map(|file| file.size)
            .sum()
    }

    /// The kept files summed up per entry, for showing one line each instead of every file.
    /// A runner that only a dropped entry needed is an entry of its own here. Ordered by
    /// each entry's first path.
    pub fn kept_by_entry(&self) -> Vec<KeptEntry<'_>> {
        let mut entries: Vec<KeptEntry> = Vec::new();
        for Kept { file, reason } in &self.kept {
            match entries.iter_mut().find(|kept| kept.entry == file.entry) {
                Some(kept) => kept.bytes += file.size,
                None => entries.push(KeptEntry {
                    entry: &file.entry,
                    reason: *reason,
                    bytes: file.size,
                }),
            }
        }
        entries
    }
}

/// The kept files of one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptEntry<'a> {
    pub entry: &'a str,
    pub reason: KeptReason,
    pub bytes: u64,
}

/// A file that stays on the kit although the new plan drops it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub file: LockedFile,
    pub reason: KeptReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptReason {
    /// The entry is `vanished` upstream.
    Vanished,
    /// The entry is `deprecated`.
    Deprecated,
    /// The entry is gone from the catalog.
    Gone,
    /// The entry is still offered, but the plan no longer picks this file, for example
    /// because a newer version replaced it or it no longer fits.
    NotPlanned,
}

impl fmt::Display for KeptReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            KeptReason::Vanished => "kept, no longer available upstream",
            KeptReason::Deprecated => "kept, deprecated upstream",
            KeptReason::Gone => "kept, no longer in the catalog",
            KeptReason::NotPlanned => "kept, no longer planned",
        })
    }
}

/// Re-resolves `old`'s selection against `catalog` and compares the result with the files
/// on the kit. `pro` is whether a Pro entitlement, checked against `catalog`, unlocks Pro
/// entries. `client_build_bytes` is the size of one `svalbard` build.
///
/// Kept files still take space, so when the plan drops files that are on the kit, it plans
/// again with the reserve raised by their size. The new lock keeps the kit's selection,
/// including entries the catalog no longer offers.
pub fn diff(old: &Lock, catalog: &Catalog, pro: bool, client_build_bytes: u64) -> Diff {
    let extra_platforms: Vec<Platform> = old
        .client
        .platforms
        .iter()
        .copied()
        .filter(|platform| {
            !old.profiles
                .iter()
                .any(|profile| profile.platform == *platform)
        })
        .collect();
    let input = Input {
        catalog,
        profiles: &old.profiles,
        extra_platforms: &extra_platforms,
        storage: old.storage,
        selection: &old.selection,
        languages: &old.languages,
        pro,
        client_build_bytes,
    };
    let on_kit: HashMap<&str, &LockedFile> = old
        .files
        .iter()
        .filter(|file| file.status != FileStatus::Pending)
        .map(|file| (file.path.as_str(), file))
        .collect();

    let mut planned = plan::plan(&input);
    let kept_bytes = dropped(&on_kit, &planned.files)
        .iter()
        .map(|file| file.size)
        .sum::<u64>();
    if kept_bytes > 0 {
        let storage = Storage {
            reserve_bytes: old.storage.reserve_bytes.saturating_add(kept_bytes),
            ..old.storage
        };
        planned = plan::plan(&Input { storage, ..input });
    }

    let running = Version::running();
    let client_version = old
        .client
        .version
        .parse::<Version>()
        .map_or(running, |version| version.max(running));
    let mut lock = planned.lock(
        &input,
        old.kit_id.clone(),
        Timestamp::now(),
        client_version.to_string(),
    );
    lock.created_at = old.created_at;
    lock.selection = old.selection.clone();

    let (mut added, mut changed, mut unchanged) = (Vec::new(), Vec::new(), Vec::new());
    for file in &lock.files {
        match on_kit.get(file.path.as_str()) {
            None => added.push(file.clone()),
            Some(present) if present.sha256 == file.sha256 => unchanged.push((*present).clone()),
            Some(_) => changed.push(file.clone()),
        }
    }
    let entries: HashMap<&str, Status> = catalog
        .entries
        .iter()
        .map(|entry| (entry.id.as_str(), entry.status))
        .collect();
    let mut kept: Vec<Kept> = dropped(&on_kit, &lock.files)
        .into_iter()
        .map(|file| Kept {
            file: LockedFile {
                status: FileStatus::Kept,
                ..file.clone()
            },
            reason: match entries.get(file.entry.as_str()) {
                None => KeptReason::Gone,
                Some(Status::Vanished) => KeptReason::Vanished,
                Some(Status::Deprecated) => KeptReason::Deprecated,
                Some(Status::Active) => KeptReason::NotPlanned,
            },
        })
        .collect();
    kept.sort_by(|a, b| a.file.path.cmp(&b.file.path));

    Diff {
        from_revision: old.catalog.revision.clone(),
        to_revision: lock.catalog.revision.clone(),
        lock,
        added,
        changed,
        kept,
        unchanged,
    }
}

/// Files on the kit that `planned` does not hold.
fn dropped<'a>(
    on_kit: &HashMap<&str, &'a LockedFile>,
    planned: &[LockedFile],
) -> Vec<&'a LockedFile> {
    let planned: HashSet<&str> = planned.iter().map(|file| file.path.as_str()).collect();
    on_kit
        .iter()
        .filter(|(path, _)| !planned.contains(*path))
        .map(|(_, file)| *file)
        .collect()
}

/// Writes the diff's lock to the kit: planned files go `pending` unless already present,
/// dropped files become `kept`. Then [`crate::sync::sync`] downloads the pending files.
pub fn apply(kit: &Path, diff: &Diff) -> Result<Lock, SyncError> {
    sync::apply_plan(kit, diff.lock.clone())
}
