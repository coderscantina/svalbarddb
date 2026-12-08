//! Pro licenses on this machine: activate and deactivate against the licensing API, keep the
//! signed entitlement in the OS config dir and on the kit, and decide Pro access offline.
//!
//! Files in the config dir: `license.json` holds this device's id and the activated key,
//! `entitlement.json` the token. A kit carries its copy at `<kit>/.svalbard/entitlement.json`.

mod api;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use svalbard_schema::{Catalog, Entitlement, KeyRing, LicenseKey, Timestamp, TokenFile};

pub use api::{Api, CatalogUrl, DEFAULT_API_URL};

const LICENSE_FILE: &str = "license.json";
const TOKEN_FILE: &str = "entitlement.json";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{message} ({code}, HTTP {status})")]
    Api {
        status: u16,
        code: String,
        message: String,
    },
    #[error("this license is active on {} devices: {}", devices.labels().len(), devices.labels().join(", "))]
    DeviceLimit { devices: ActiveDevices },
    #[error("cannot reach the licensing API: {0}")]
    Http(#[from] reqwest::Error),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("entitlement: {0}")]
    Token(#[from] svalbard_schema::Error),
    #[error("the licensing API returned an entitlement for another key or device")]
    TokenMismatch,
    #[error("no license is activated on this device")]
    NotActivated,
    #[error("cannot find the config dir: set SVALBARD_CONFIG_DIR")]
    NoConfigDir,
}

/// The devices holding a key's slots, as `409 device_limit` reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveDevices {
    Listed(Vec<Device>),
    /// An API that does not send `devices` yet names only the labels.
    Labels(Vec<String>),
}

impl ActiveDevices {
    pub fn labels(&self) -> Vec<&str> {
        match self {
            Self::Listed(devices) => devices.iter().map(|device| device.label.as_str()).collect(),
            Self::Labels(labels) => labels.iter().map(String::as_str).collect(),
        }
    }
}

/// One active device of a key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Device {
    pub device_id: String,
    pub label: String,
    pub activated_at: Timestamp,
}

/// Which device [`deactivate`] freed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freed {
    ThisDevice,
    OtherDevice,
}

/// What a machine with this config dir and kit may use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    Free,
    Pro(Entitlement),
    /// The token verifies, but the catalog lists its license as revoked.
    Revoked(Entitlement),
}

/// `license.json` in the config dir.
#[derive(Debug, Default, Serialize, Deserialize)]
struct LocalLicense {
    device_id: Option<String>,
    key: Option<String>,
}

/// `SVALBARD_CONFIG_DIR`, or `svalbard` in the OS config dir: `~/Library/Application Support`
/// on macOS, `%APPDATA%` on Windows, `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
pub fn config_dir() -> Result<PathBuf, Error> {
    let env = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(dir) = env("SVALBARD_CONFIG_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let base = if cfg!(target_os = "macos") {
        env("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else if cfg!(windows) {
        env("APPDATA").map(PathBuf::from)
    } else {
        env("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    base.map(|base| base.join("svalbard"))
        .ok_or(Error::NoConfigDir)
}

/// The licensing API's limit for a device label, in characters.
pub const MAX_LABEL_CHARS: usize = 64;

/// The label a device gets when the user names none: the hostname cut to
/// [`MAX_LABEL_CHARS`], or `svalbard device` without one.
pub fn default_device_label(hostname: Option<&str>) -> String {
    match hostname.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => name.chars().take(MAX_LABEL_CHARS).collect(),
        None => "svalbard device".to_owned(),
    }
}

/// `<kit>/.svalbard/entitlement.json`.
pub fn kit_token_path(kit: &Path) -> PathBuf {
    kit.join(".svalbard").join(TOKEN_FILE)
}

/// Activates this device and stores the token in `config_dir` and, when given, on the kit.
/// The token must verify against `ring` and match the key and device before it is stored.
pub fn activate(
    api: &Api,
    config_dir: &Path,
    kit: Option<&Path>,
    key: &LicenseKey,
    device_label: &str,
    ring: &KeyRing,
    now: Timestamp,
) -> Result<Entitlement, Error> {
    let license_path = config_dir.join(LICENSE_FILE);
    let mut local: LocalLicense = read_json(&license_path)?.unwrap_or_default();
    let device_id = local.device_id.get_or_insert_with(new_device_id).clone();
    // Keep the device id even when activation fails, so a retry does not take a new slot.
    write_json(&license_path, &local)?;

    let token = api.activate(key, &device_id, device_label)?;
    let entitlement = svalbard_schema::verify_entitlement(&token, ring, now)?;
    if entitlement.license_hash != key.hash() || entitlement.device_id != device_id {
        return Err(Error::TokenMismatch);
    }

    write_json(&config_dir.join(TOKEN_FILE), &token)?;
    if let Some(kit) = kit {
        write_json(&kit_token_path(kit), &token)?;
    }
    local.key = Some(key.to_string());
    write_json(&license_path, &local)?;
    Ok(entitlement)
}

/// Frees a device's slot: `device`, or this machine's when `None`. `key` defaults to the
/// activated key. The kit token is removed only when it was issued to the freed device, and
/// this machine's token and key only when the freed device is this one.
pub fn deactivate(
    api: &Api,
    config_dir: &Path,
    kit: Option<&Path>,
    key: Option<&LicenseKey>,
    device: Option<&str>,
) -> Result<Freed, Error> {
    let license_path = config_dir.join(LICENSE_FILE);
    let mut local: LocalLicense = read_json(&license_path)?.unwrap_or_default();
    let device_id = device
        .map(|id| id.trim().to_ascii_lowercase())
        .or_else(|| local.device_id.clone())
        .ok_or(Error::NotActivated)?;
    let key = match key {
        Some(key) => *key,
        None => {
            let stored = local.key.as_deref().ok_or(Error::NotActivated)?;
            LicenseKey::parse(stored)?
        }
    };

    api.deactivate(&key, &device_id)?;

    if let Some(kit) = kit {
        let path = kit_token_path(kit);
        if token_device(&path)?.is_some_and(|id| id == device_id) {
            remove(&path)?;
        }
    }
    if local.device_id.as_ref() != Some(&device_id) {
        return Ok(Freed::OtherDevice);
    }
    remove(&config_dir.join(TOKEN_FILE))?;
    local.key = None;
    write_json(&license_path, &local)?;
    Ok(Freed::ThisDevice)
}

/// Pro access from the config dir's token or the kit's, verified offline at `now`. The catalog,
/// when known, revokes licenses. With no token, access is free. A token that fails to verify
/// is an error unless the other one grants Pro.
pub fn access(
    config_dir: &Path,
    kit: Option<&Path>,
    ring: &KeyRing,
    catalog: Option<&Catalog>,
    now: Timestamp,
) -> Result<Access, Error> {
    let mut paths = vec![config_dir.join(TOKEN_FILE)];
    paths.extend(kit.map(kit_token_path));

    let mut revoked = None;
    let mut first_error = None;
    for path in paths {
        match load_entitlement(&path, ring, now) {
            Ok(None) => {}
            Ok(Some(entitlement)) => {
                if catalog.is_some_and(|catalog| catalog.is_revoked(&entitlement.license_hash)) {
                    revoked.get_or_insert(entitlement);
                } else {
                    return Ok(Access::Pro(entitlement));
                }
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match (revoked, first_error) {
        (Some(entitlement), _) => Ok(Access::Revoked(entitlement)),
        (None, Some(error)) => Err(error),
        (None, None) => Ok(Access::Free),
    }
}

/// The token that unlocks the Pro catalog download: the config dir's, else the kit's, the
/// first that verifies at `now`. A machine that never activated uses the token copied onto
/// the kit. `None` when neither exists; an error when tokens exist but none verifies.
pub fn pro_token(
    config_dir: &Path,
    kit: Option<&Path>,
    ring: &KeyRing,
    now: Timestamp,
) -> Result<Option<(TokenFile, Entitlement)>, Error> {
    let mut paths = vec![config_dir.join(TOKEN_FILE)];
    paths.extend(kit.map(kit_token_path));
    let mut first_error = None;
    for path in paths {
        let verified = read_json::<TokenFile>(&path).and_then(|token| {
            token
                .map(|token| {
                    let entitlement = svalbard_schema::verify_entitlement(&token, ring, now)?;
                    Ok((token, entitlement))
                })
                .transpose()
        });
        match verified {
            Ok(Some(found)) => return Ok(Some(found)),
            Ok(None) => {}
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    first_error.map_or(Ok(None), Err)
}

/// Reads and verifies a token file. `None` when it does not exist.
pub fn load_entitlement(
    path: &Path,
    ring: &KeyRing,
    now: Timestamp,
) -> Result<Option<Entitlement>, Error> {
    let Some(token) = read_json::<TokenFile>(path)? else {
        return Ok(None);
    };
    Ok(Some(svalbard_schema::verify_entitlement(
        &token, ring, now,
    )?))
}

/// The device id inside a token, read without verifying it.
fn token_device(path: &Path) -> Result<Option<String>, Error> {
    #[derive(Deserialize)]
    struct DeviceOnly {
        device_id: String,
    }
    let Some(token) = read_json::<TokenFile>(path)? else {
        return Ok(None);
    };
    let payload = BASE64
        .decode(token.payload.trim())
        .map_err(svalbard_schema::Error::from)?;
    let device: DeviceOnly =
        serde_json::from_slice(&payload).map_err(svalbard_schema::Error::from)?;
    Ok(Some(device.device_id))
}

/// A random version 4 UUID, lowercase and hyphenated.
fn new_device_id() -> String {
    let mut bytes: [u8; 16] = rand::random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, Error> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(io_error(path, source)),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|source| Error::Json {
            path: path.to_owned(),
            source,
        })
}

/// Writes through a temp file and a rename, readable by the owner only on Unix since
/// `license.json` holds the key.
fn write_json(path: &Path, value: &impl Serialize) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|source| io_error(dir, source))?;
    }
    let mut json = serde_json::to_vec_pretty(value).map_err(|source| Error::Json {
        path: path.to_owned(),
        source,
    })?;
    json.push(b'\n');
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, json).map_err(|source| io_error(&temp, source))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))
            .map_err(|source| io_error(&temp, source))?;
    }
    fs::rename(&temp, path).map_err(|source| io_error(path, source))
}

fn remove(path: &Path) -> Result<(), Error> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(io_error(path, error)),
        _ => Ok(()),
    }
}

fn io_error(path: &Path, source: io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_are_v4_uuids() {
        let id = new_device_id();
        let groups: Vec<&str> = id.split('-').collect();
        assert_eq!(
            groups.iter().map(|g| g.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(groups[2].starts_with('4'));
        assert!(matches!(&groups[3][..1], "8" | "9" | "a" | "b"));
        assert_ne!(id, new_device_id());
    }

    #[test]
    fn default_labels_fit_the_api_limit() {
        let long = "x".repeat(80);
        assert_eq!(
            default_device_label(Some(&long)).chars().count(),
            MAX_LABEL_CHARS
        );
        assert_eq!(default_device_label(Some(" studio ")), "studio");
        assert_eq!(default_device_label(Some("")), "svalbard device");
        assert_eq!(default_device_label(None), "svalbard device");
    }
}
