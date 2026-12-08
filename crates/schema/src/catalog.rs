use std::collections::BTreeMap;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::kit::Gpu;

/// What an entry is for. A closed set: adding a slot is a schema change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Slot {
    Chat,
    ChatUncensored,
    Image,
    Video,
    Stt,
    Tts,
    Music,
    Library,
    Tool,
    Runner,
}

impl Slot {
    /// Runner and tool entries ship per-platform builds instead of hardware requirements.
    pub fn has_platform_variants(self) -> bool {
        matches!(self, Slot::Runner | Slot::Tool)
    }

    /// The serde name, such as `chat-uncensored`.
    pub fn as_str(self) -> &'static str {
        match self {
            Slot::Chat => "chat",
            Slot::ChatUncensored => "chat-uncensored",
            Slot::Image => "image",
            Slot::Video => "video",
            Slot::Stt => "stt",
            Slot::Tts => "tts",
            Slot::Music => "music",
            Slot::Library => "library",
            Slot::Tool => "tool",
            Slot::Runner => "runner",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tier {
    Free,
    Pro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Active,
    Deprecated,
    Vanished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    MacosArm64,
    WindowsX64,
    LinuxX64,
    LinuxArm64,
}

impl Platform {
    pub const ALL: [Platform; 4] = [
        Platform::MacosArm64,
        Platform::WindowsX64,
        Platform::LinuxX64,
        Platform::LinuxArm64,
    ];

    /// The serde name, such as `macos-arm64`.
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::MacosArm64 => "macos-arm64",
            Platform::WindowsX64 => "windows-x64",
            Platform::LinuxX64 => "linux-x64",
            Platform::LinuxArm64 => "linux-arm64",
        }
    }
}

/// One catalog entry. The same type reads a curator's TOML source file and an entry of the
/// compiled JSON catalog. Deserializing rejects variants whose shape does not match the slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct Entry {
    pub id: String,
    pub slot: Slot,
    pub name: String,
    pub summary: String,
    pub tier: Tier,
    pub license: String,
    pub license_url: String,
    pub redistributable: bool,
    pub upstream: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub languages: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    pub variants: Variants,
}

impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entry = Entry::deserialize(deserializer)?;
        if entry.variants.is_empty() {
            return Err(serde::de::Error::custom(format!(
                "entry {:?} has no variants",
                entry.id
            )));
        }
        let platform_shaped = matches!(entry.variants, Variants::Platform(_));
        if platform_shaped != entry.slot.has_platform_variants() {
            let expected = if entry.slot.has_platform_variants() {
                "per-platform variants with `platforms`"
            } else {
                "hardware variants with `min_ram_gb`, `runners` and `files`"
            };
            return Err(serde::de::Error::custom(format!(
                "entry {:?} in slot {:?} needs {expected}",
                entry.id, entry.slot
            )));
        }
        Ok(entry)
    }
}

impl Serialize for Entry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Entry::serialize(self, serializer)
    }
}

/// The variants of an entry, strongest first. Runner and tool entries use `Platform`,
/// every other slot uses `Hardware`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Variants {
    Hardware(Vec<HardwareVariant>),
    Platform(Vec<PlatformVariant>),
}

impl Variants {
    pub fn len(&self) -> usize {
        match self {
            Variants::Hardware(variants) => variants.len(),
            Variants::Platform(variants) => variants.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether a variant has this id.
    pub fn contains(&self, id: &str) -> bool {
        match self {
            Variants::Hardware(variants) => variants.iter().any(|variant| variant.id == id),
            Variants::Platform(variants) => variants.iter().any(|variant| variant.id == id),
        }
    }
}

/// A model, library or other loadable variant with the hardware it needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HardwareVariant {
    pub id: String,
    pub label: String,
    pub min_ram_gb: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_vram_gb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_unified_gb: Option<u32>,
    pub runners: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tested_profiles: Vec<String>,
    pub files: Vec<FileRef>,
    /// Arguments per runner id that load this variant, put where the runner build's
    /// `launch` has `{args}`. `{model}` stands for this variant's directory on the kit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub launch: BTreeMap<String, Vec<String>>,
}

/// A runner or tool version with one build per platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformVariant {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub platforms: Vec<PlatformBuild>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformBuild {
    pub platform: Platform,
    pub files: Vec<FileRef>,
    /// Paths of `files` to unpack, in order, into the build's directory on the host
    /// (`{dir}`) before the first launch. `.zip`, `.tar.gz`, `.tgz`, `.tar.bz2`, `.tar.xz`
    /// and `.7z`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extract: Vec<String>,
    /// Commands run once in `{dir}` after unpacking, such as an offline `pip install`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup: Vec<Vec<String>>,
    /// Environment for `setup` and `launch`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// The command that starts the runner or tool. `{args}` as a whole argument takes the
    /// loaded variant's `launch` arguments for this runner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launch: Vec<String>,
    /// The web UI `svalbard launch` opens in the browser once it answers, such as
    /// `http://127.0.0.1:8080/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    /// Relative to the variant directory on the kit.
    pub path: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// A hardware profile template curators test against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogProfile {
    pub id: String,
    pub label: String,
    pub platform: Platform,
    pub ram_gb: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_gb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unified_gb: Option<u32>,
    pub gpu: Gpu,
}

/// The catalog-level fields curators keep in `catalog/catalog.toml`, next to the entry
/// sources. A build fills `revision` and `issued_at` when the source leaves them out, and
/// may add revoked license hashes from other sources to `revoked_licenses`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issued_at: Option<Timestamp>,
    pub minimum_client: String,
    /// Lowercase hex sha256 of revoked license keys.
    #[serde(default)]
    pub revoked_licenses: Vec<String>,
    pub profiles: Vec<CatalogProfile>,
}

/// The compiled catalog, published as canonical JSON with a detached signature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub schema: u32,
    pub revision: String,
    pub issued_at: Timestamp,
    pub tier: Tier,
    pub entries: Vec<Entry>,
    pub profiles: Vec<CatalogProfile>,
    /// Lowercase hex sha256 of revoked license keys, see [`crate::LicenseKey::hash`].
    pub revoked_licenses: Vec<String>,
    pub minimum_client: String,
}

impl Catalog {
    pub fn is_revoked(&self, license_hash: &str) -> bool {
        self.revoked_licenses
            .iter()
            .any(|hash| hash == license_hash)
    }
}
