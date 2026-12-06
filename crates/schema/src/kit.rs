use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::catalog::{Platform, Slot, Tier};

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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
pub struct CatalogRef {
    pub tier: Tier,
    pub revision: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storage {
    pub capacity_bytes: u64,
    pub reserve_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub slot: Slot,
    pub entry: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
pub struct ClientInfo {
    pub version: String,
    pub platforms: Vec<Platform>,
}
