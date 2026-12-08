use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Entry, FileRef, Platform, Slot, Tier, Variants};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Gpu {
    Apple,
    Nvidia,
    Amd,
    Intel,
    None,
}

/// One machine the kit serves. Absent memory sizes and `template` serialize as `null`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostProfile {
    pub id: String,
    /// Catalog profile id, or `None` for a detected machine.
    pub template: Option<String>,
    pub label: String,
    pub platform: Platform,
    pub ram_gb: u32,
    pub vram_gb: Option<u32>,
    pub unified_gb: Option<u32>,
    pub gpu: Gpu,
}

/// `svalbard.lock.json` at the kit root.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    pub lock_version: u32,
    pub kit_id: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub catalog: CatalogRef,
    pub storage: Storage,
    pub profiles: Vec<HostProfile>,
    pub languages: Vec<String>,
    pub selection: Vec<Selection>,
    pub files: Vec<LockedFile>,
    pub client: ClientInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogRef {
    pub tier: Tier,
    pub revision: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Storage {
    pub capacity_bytes: u64,
    pub reserve_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub slot: Slot,
    pub entry: String,
    /// A variant the user pinned. The planner uses it on every profile it fits and the best
    /// fitting variant elsewhere. Absent when unset, so older releases read the lock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedFile {
    /// Relative to the kit root.
    pub path: String,
    pub entry: String,
    pub variant: String,
    pub size: u64,
    pub sha256: String,
    pub status: FileStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileStatus {
    Present,
    Kept,
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInfo {
    pub version: String,
    pub platforms: Vec<Platform>,
}

/// Directory of a variant on the kit, relative to the kit root, as the kit layout contract
/// places it: `models/<slot>/<entry>/<variant>`, `library/<entry>/<variant>`,
/// `runners/<platform>/<entry>/<variant>` or `tools/<platform>/<entry>/<variant>`.
/// `platform` is the build's platform for runner and tool entries and ignored otherwise.
pub fn variant_dir(slot: Slot, entry: &str, variant: &str, platform: Option<Platform>) -> String {
    let platform = platform.map_or("unknown-platform", Platform::as_str);
    match slot {
        Slot::Runner => format!("runners/{platform}/{entry}/{variant}"),
        Slot::Tool => format!("tools/{platform}/{entry}/{variant}"),
        Slot::Library => format!("library/{entry}/{variant}"),
        slot => format!("models/{}/{entry}/{variant}", slot.as_str()),
    }
}

/// One file of the catalog with its place on a kit.
#[derive(Debug, Clone, Copy)]
pub struct KitFile<'a> {
    pub entry: &'a Entry,
    pub variant: &'a str,
    /// The build's platform for runner and tool entries.
    pub platform: Option<Platform>,
    pub file: &'a FileRef,
}

impl KitFile<'_> {
    /// Relative to the kit root, the `path` of its `files` record in the lock.
    pub fn path(&self) -> String {
        let dir = variant_dir(self.entry.slot, &self.entry.id, self.variant, self.platform);
        format!("{dir}/{}", self.file.path)
    }
}

impl Catalog {
    /// Every file of every variant and platform build, in catalog order.
    pub fn kit_files(&self) -> impl Iterator<Item = KitFile<'_>> {
        self.entries.iter().flat_map(|entry| {
            let files: Vec<KitFile<'_>> = match &entry.variants {
                Variants::Hardware(variants) => variants
                    .iter()
                    .flat_map(|variant| {
                        variant.files.iter().map(move |file| KitFile {
                            entry,
                            variant: &variant.id,
                            platform: None,
                            file,
                        })
                    })
                    .collect(),
                Variants::Platform(variants) => variants
                    .iter()
                    .flat_map(|variant| {
                        variant.platforms.iter().flat_map(move |build| {
                            build.files.iter().map(move |file| KitFile {
                                entry,
                                variant: &variant.id,
                                platform: Some(build.platform),
                                file,
                            })
                        })
                    })
                    .collect(),
            };
            files
        })
    }
}
