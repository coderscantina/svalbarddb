//! Self-update: fetch and verify the signed release manifest (`docs/contracts/release.md`)
//! and replace the `svalbard` builds on the kit and on the host.
//!
//! [`fetch`] the manifest, collect the [`targets`] and [`install`] the release on them. Each
//! target gets its own [`Outcome`]; a failed one is left as it was.

use std::collections::HashMap;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};
use svalbard_schema::{Platform, ReleaseBuild, ReleaseManifest};
use tokio::io::AsyncWriteExt;

use super::{Version, VersionError};
use crate::sync::{FileError, binary_path, hex};
use crate::{host, trust};

/// The latest release's manifest. Its signature is at the same URL plus `.sig`.
pub const DEFAULT_RELEASE_URL: &str = "https://releases.svalbarddb.com/release.json";

/// A verified release manifest with its parsed version.
#[derive(Debug, Clone)]
pub struct Release {
    pub manifest: ReleaseManifest,
    pub version: Version,
}

#[derive(Debug, thiserror::Error)]
pub enum ReleaseError {
    #[error("downloading {url}: {source}")]
    Fetch { url: String, source: FileError },
    #[error("the release manifest failed verification: {0}")]
    Verify(#[from] svalbard_schema::Error),
    #[error("the release manifest has a bad version: {0}")]
    Version(#[from] VersionError),
}

/// Downloads `url` and `<url>.sig` and verifies them against the built-in keys before
/// parsing.
pub async fn fetch(client: &reqwest::Client, url: &str) -> Result<Release, ReleaseError> {
    let bytes = get(client, url).await?;
    let signature =
        String::from_utf8_lossy(&get(client, &format!("{url}.sig")).await?).into_owned();
    let manifest = svalbard_schema::verify_release(&bytes, &signature, &trust::key_ring())?;
    let version = manifest.version.parse()?;
    Ok(Release { manifest, version })
}

async fn get(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, ReleaseError> {
    let fail = |source: FileError| ReleaseError::Fetch {
        url: url.to_owned(),
        source,
    };
    let response = client.get(url).send().await.map_err(|e| fail(e.into()))?;
    if !response.status().is_success() {
        return Err(fail(FileError::Http(response.status())));
    }
    Ok(response.bytes().await.map_err(|e| fail(e.into()))?.to_vec())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// `bin/<platform>/` on the kit.
    Kit,
    /// The binary `svalbard` runs from on this machine.
    Host,
}

/// One `svalbard` executable to keep at the release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub place: Place,
    pub platform: Platform,
    pub path: PathBuf,
}

/// A package manager that owns the host binary and updates it itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageManager {
    Homebrew,
    Nix,
}

impl PackageManager {
    /// The manager owning `path`, judged by its install tree.
    pub fn owning(path: &Path) -> Option<Self> {
        let path = path.to_string_lossy();
        if path.contains("/Cellar/") || path.contains("/homebrew/") {
            Some(Self::Homebrew)
        } else if path.contains("/nix/store/") {
            Some(Self::Nix)
        } else {
            None
        }
    }

    /// What the user runs instead, for example `brew upgrade svalbard`.
    pub fn advice(self) -> &'static str {
        match self {
            Self::Homebrew => "brew upgrade svalbard",
            Self::Nix => "update it through your Nix profile or configuration",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Targets {
    pub list: Vec<Target>,
    /// The host binary when a package manager owns it. It is not in `list`.
    pub managed_host: Option<(PathBuf, PackageManager)>,
}

/// The kit build of every platform in `platforms` and the `host` binary (usually
/// `std::env::current_exe()`). The host binary is left out when it is one of the kit builds,
/// when a package manager owns it, or when this platform has no builds.
pub fn targets(kit: &Path, platforms: &[Platform], host: &Path) -> Targets {
    let mut list: Vec<Target> = platforms
        .iter()
        .map(|&platform| Target {
            place: Place::Kit,
            platform,
            path: kit.join(binary_path(platform)),
        })
        .collect();
    let host = host.canonicalize().unwrap_or_else(|_| host.to_owned());
    let on_kit = list
        .iter()
        .any(|target| target.path.canonicalize().is_ok_and(|path| path == host));
    let mut managed_host = None;
    if !on_kit {
        if let Some(manager) = PackageManager::owning(&host) {
            managed_host = Some((host, manager));
        } else if let Some(platform) = running_platform() {
            list.push(Target {
                place: Place::Host,
                platform,
                path: host,
            });
        }
    }
    Targets { list, managed_host }
}

/// What [`install`] did at one target.
#[derive(Debug)]
pub enum Outcome {
    /// The target already is the release's build.
    UpToDate,
    /// The release is not newer than the running build and the target has a build, so it is
    /// left alone.
    NotNewer,
    /// The release has no build for the target's platform.
    NoBuild,
    /// The release's build is in place. The one it replaced, if any, is at `previous`.
    Installed { previous: Option<PathBuf> },
    /// Nothing changed at the target.
    Failed(InstallError),
}

#[derive(Debug)]
pub struct TargetResult {
    pub target: Target,
    pub outcome: Outcome,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("download: {0}")]
    Download(#[from] FileError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(
        "the new build answered --version with {got:?} instead of {expected:?}, kept the previous build"
    )]
    Check { expected: String, got: String },
}

/// Puts the release's build at each target that needs it. A target is installed when the
/// release is newer than the running build, or when it has no build at all. Builds for this
/// platform must answer `--version` with the release's version or are rolled back; builds for
/// other platforms cannot run here and are not checked. A build is downloaded once: a later
/// target of the same platform copies it from a target that already holds it.
pub async fn install(
    client: &reqwest::Client,
    release: &Release,
    targets: &[Target],
) -> Vec<TargetResult> {
    let newer = release.version > Version::running();
    let here = running_platform();
    let mut verified: HashMap<Platform, PathBuf> = HashMap::new();
    let mut results = Vec::with_capacity(targets.len());
    for target in targets {
        let source = verified.get(&target.platform).map(PathBuf::as_path);
        let outcome = match install_one(client, release, target, newer, here, source).await {
            Ok(outcome) => outcome,
            Err(error) => Outcome::Failed(error),
        };
        if matches!(outcome, Outcome::UpToDate | Outcome::Installed { .. }) {
            verified
                .entry(target.platform)
                .or_insert_with(|| target.path.clone());
        }
        results.push(TargetResult {
            target: target.clone(),
            outcome,
        });
    }
    results
}

async fn install_one(
    client: &reqwest::Client,
    release: &Release,
    target: &Target,
    newer: bool,
    here: Option<Platform>,
    source: Option<&Path>,
) -> Result<Outcome, InstallError> {
    let path = &target.path;
    let Some(build) = release.manifest.build(target.platform) else {
        return Ok(Outcome::NoBuild);
    };
    let exists = match std::fs::metadata(path) {
        Ok(meta) if meta.len() == build.size => {
            if sha256(path).map_err(io(path))? == build.sha256 {
                return Ok(Outcome::UpToDate);
            }
            true
        }
        Ok(_) => true,
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(io(path)(error)),
    };
    if exists && !newer {
        return Ok(Outcome::NotNewer);
    }

    let dir = path.parent().expect("targets are files in a directory");
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let fetched = match source {
        Some(source) => copy_verified(source, build, &tmp).await,
        None => download(client, build, &tmp).await,
    };
    if let Err(error) = fetched {
        let _ = std::fs::remove_file(&tmp);
        return Err(error.into());
    }

    // The old build is renamed, not deleted: Windows cannot delete or overwrite a running
    // executable but can rename it, and the rename keeps it for a rollback.
    let previous = exists.then(|| previous_path(path));
    if let Some(previous) = &previous {
        std::fs::rename(path, previous).map_err(io(path))?;
    }
    if let Err(error) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        if let Some(previous) = &previous {
            std::fs::rename(previous, path).map_err(io(path))?;
        }
        return Err(io(path)(error));
    }

    if here == Some(target.platform) {
        let expected = format!("svalbard {}", release.version);
        let got = match version_output(path) {
            Ok(output) => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
            Err(error) => error.to_string(),
        };
        if got != expected {
            put_back(path, previous.as_deref()).map_err(io(path))?;
            return Err(InstallError::Check { expected, got });
        }
    }
    Ok(Outcome::Installed { previous })
}

/// Runs `path --version`. Retries briefly while Linux reports the file busy: a child forked
/// by another thread can still hold the write handle of a file just written (ETXTBSY).
fn version_output(path: &Path) -> std::io::Result<std::process::Output> {
    let mut attempt = 0;
    loop {
        match Command::new(path).arg("--version").output() {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy && attempt < 10 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

/// Where the build a new one replaces is kept: `svalbard.previous`, or
/// `svalbard.previous.exe` on Windows.
pub fn previous_path(path: &Path) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(".previous");
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

/// Undoes a replacement: the previous build moves back, or the new one goes when there was
/// none.
fn put_back(path: &Path, previous: Option<&Path>) -> std::io::Result<()> {
    match previous {
        Some(previous) => std::fs::rename(previous, path),
        None => std::fs::remove_file(path),
    }
}

/// Streams `build` into `to`, never more than its size, and checks size and sha256.
async fn download(
    client: &reqwest::Client,
    build: &ReleaseBuild,
    to: &Path,
) -> Result<(), FileError> {
    let mut response = client.get(&build.url).send().await?;
    if !response.status().is_success() {
        return Err(FileError::Http(response.status()));
    }
    let mut file = tokio::fs::File::create(to).await?;
    let mut hasher = Sha256::new();
    let mut have = 0;
    while let Some(chunk) = response.chunk().await? {
        have += chunk.len() as u64;
        if have > build.size {
            return Err(FileError::Size {
                expected: build.size,
                actual: have,
            });
        }
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
    }
    file.sync_all().await?;
    if have != build.size {
        return Err(FileError::Size {
            expected: build.size,
            actual: have,
        });
    }
    check_hash(build, hex(&hasher.finalize()))?;
    make_executable(to).await
}

/// Copies a build another target already holds and checks the copy as if downloaded.
async fn copy_verified(from: &Path, build: &ReleaseBuild, to: &Path) -> Result<(), FileError> {
    tokio::fs::copy(from, to).await?;
    let actual = tokio::fs::metadata(to).await?.len();
    if actual != build.size {
        return Err(FileError::Size {
            expected: build.size,
            actual,
        });
    }
    check_hash(build, sha256(to)?)?;
    make_executable(to).await
}

fn check_hash(build: &ReleaseBuild, actual: String) -> Result<(), FileError> {
    if actual == build.sha256 {
        Ok(())
    } else {
        Err(FileError::Hash {
            expected: build.sha256.clone(),
            actual,
        })
    }
}

async fn make_executable(path: &Path) -> Result<(), FileError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).await?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&buffer[..read]);
    }
}

fn running_platform() -> Option<Platform> {
    host::platform(std::env::consts::OS, std::env::consts::ARCH)
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> InstallError {
    let path = path.to_owned();
    move |source| InstallError::Io { path, source }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_keeps_the_extension() {
        assert_eq!(
            previous_path(Path::new("bin/linux-x64/svalbard")),
            Path::new("bin/linux-x64/svalbard.previous")
        );
        assert_eq!(
            previous_path(Path::new("bin/windows-x64/svalbard.exe")),
            Path::new("bin/windows-x64/svalbard.previous.exe")
        );
    }

    #[test]
    fn package_managers_own_their_trees() {
        let owner = |path: &str| PackageManager::owning(Path::new(path));
        assert_eq!(
            owner("/opt/homebrew/Cellar/svalbard/2026.12.0/bin/svalbard"),
            Some(PackageManager::Homebrew)
        );
        assert_eq!(
            owner("/nix/store/abc-svalbard/bin/svalbard"),
            Some(PackageManager::Nix)
        );
        assert_eq!(owner("/usr/local/bin/svalbard"), None);
    }
}
