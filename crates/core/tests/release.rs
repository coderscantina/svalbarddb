//! Self-update against the local fixture server: install with one download per build,
//! tampered manifests and binaries, rollback and a second run that finds nothing to do.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};
use svalbard_core::host;
use svalbard_core::sync::{FileError, binary_path};
use svalbard_core::update::release::{
    self, InstallError, Outcome, Place, Release, ReleaseError, Target, previous_path,
};
use svalbard_fixtures::{Fault, FixtureServer, test_signing_key};
use svalbard_schema::{Platform, ReleaseBuild, ReleaseManifest, SigningKey, Timestamp};

const NEW: &str = "2099.1.0";
const OLD: &str = "2026.12.0";

/// A fake `svalbard` for this platform that answers `--version`.
fn script(version: &str) -> Vec<u8> {
    format!("#!/bin/sh\necho svalbard {version}\n").into_bytes()
}

fn here() -> Platform {
    host::platform(std::env::consts::OS, std::env::consts::ARCH).expect("a supported platform")
}

/// A supported platform other than this one, whose builds cannot run here.
fn elsewhere() -> Platform {
    if here() == Platform::LinuxX64 {
        Platform::MacosArm64
    } else {
        Platform::LinuxX64
    }
}

struct Setup {
    server: FixtureServer,
    client: reqwest::Client,
    kit: PathBuf,
    host: PathBuf,
}

impl Setup {
    /// A kit with the old build for this platform and a host binary outside it.
    fn new(name: &str) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("release-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        let setup = Self {
            server: FixtureServer::start().unwrap(),
            client: reqwest::Client::new(),
            kit: dir.join("kit"),
            host: dir.join("host/svalbard"),
        };
        write_exe(&setup.kit.join(binary_path(here())), &script(OLD));
        write_exe(&setup.host, &script(OLD));
        setup
    }

    /// Publishes the binaries and a manifest signed with `key`, returning the manifest URL.
    fn publish(&self, builds: &[(Platform, &[u8])], key: &SigningKey) -> String {
        let builds = builds
            .iter()
            .map(|(platform, bytes)| {
                let path = format!("/releases/{NEW}/{}/svalbard", platform.as_str());
                self.server.publish(&path, bytes.to_vec());
                ReleaseBuild {
                    platform: *platform,
                    url: format!("{}{path}", self.server.base_url()),
                    size: bytes.len() as u64,
                    sha256: sha256(bytes),
                }
            })
            .collect();
        let manifest = ReleaseManifest {
            schema: 1,
            version: NEW.into(),
            released_at: Timestamp::now(),
            builds,
        };
        let (json, signature) = svalbard_schema::sign_release(&manifest, key).unwrap();
        self.server.publish("/release.json", json);
        self.server.publish("/release.json.sig", signature);
        format!("{}/release.json", self.server.base_url())
    }

    fn targets(&self, platforms: &[Platform]) -> Vec<Target> {
        let targets = release::targets(&self.kit, platforms, &self.host);
        assert_eq!(targets.managed_host, None);
        targets.list
    }

    async fn install(&self, url: &str, targets: &[Target]) -> Vec<Outcome> {
        let release: Release = release::fetch(&self.client, url).await.unwrap();
        release::install(&self.client, &release, targets)
            .await
            .into_iter()
            .map(|result| result.outcome)
            .collect()
    }
}

fn write_exe(path: &Path, bytes: &[u8]) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn version_of(path: &Path) -> String {
    let output = Command::new(path).arg("--version").output().unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[tokio::test]
async fn installs_the_release_at_each_target_and_keeps_the_previous_build() {
    let setup = Setup::new("install");
    let other = b"a build for another platform".as_slice();
    let new = script(NEW);
    let url = setup.publish(
        &[(here(), &new), (elsewhere(), other)],
        &test_signing_key().unwrap(),
    );
    let targets = setup.targets(&[here(), elsewhere(), Platform::WindowsX64]);
    assert_eq!(
        targets.iter().map(|t| t.place).collect::<Vec<_>>(),
        [Place::Kit, Place::Kit, Place::Kit, Place::Host]
    );
    let hits = |platform: Platform| {
        let path = format!("/releases/{NEW}/{}/svalbard", platform.as_str());
        setup.server.hits(&path)
    };

    let outcomes = setup.install(&url, &targets).await;
    assert!(
        matches!(
            &outcomes[..],
            [
                Outcome::Installed { previous: Some(_) },
                Outcome::Installed { previous: None },
                Outcome::NoBuild,
                Outcome::Installed { previous: Some(_) },
            ]
        ),
        "{outcomes:?}"
    );
    for path in [setup.kit.join(binary_path(here())), setup.host.clone()] {
        assert_eq!(version_of(&path), format!("svalbard {NEW}"));
        assert_eq!(std::fs::read(previous_path(&path)).unwrap(), script(OLD));
    }
    let other_path = setup.kit.join(binary_path(elsewhere()));
    assert_eq!(std::fs::read(&other_path).unwrap(), other);
    assert!(!previous_path(&other_path).exists());
    // The host copies this platform's build from the kit instead of downloading it again.
    assert_eq!((hits(here()), hits(elsewhere())), (1, 1));

    // A second run finds every target up to date and downloads nothing.
    let before = (hits(here()), hits(elsewhere()));
    let outcomes = setup.install(&url, &targets).await;
    assert!(
        matches!(
            &outcomes[..],
            [
                Outcome::UpToDate,
                Outcome::UpToDate,
                Outcome::NoBuild,
                Outcome::UpToDate
            ]
        ),
        "{outcomes:?}"
    );
    assert_eq!((hits(here()), hits(elsewhere())), before);
}

#[tokio::test]
async fn refuses_a_tampered_manifest() {
    let setup = Setup::new("tampered-manifest");
    let url = setup.publish(&[(here(), &script(NEW))], &test_signing_key().unwrap());
    let json = reqwest::get(&url).await.unwrap().bytes().await.unwrap();
    let changed = String::from_utf8(json.to_vec())
        .unwrap()
        .replace(NEW, "2099.2.0");
    setup.server.publish("/release.json", changed);
    let error = release::fetch(&setup.client, &url).await.unwrap_err();
    assert!(matches!(error, ReleaseError::Verify(_)), "{error}");

    let url = setup.publish(&[(here(), &script(NEW))], &SigningKey::from_bytes(&[7; 32]));
    let error = release::fetch(&setup.client, &url).await.unwrap_err();
    assert!(matches!(error, ReleaseError::Verify(_)), "{error}");
}

#[tokio::test]
async fn refuses_a_tampered_binary_and_keeps_the_old_one() {
    let setup = Setup::new("tampered-binary");
    let url = setup.publish(&[(here(), &script(NEW))], &test_signing_key().unwrap());
    let path = format!("/releases/{NEW}/{}/svalbard", here().as_str());
    setup.server.inject(&path, Fault::Corrupt);
    let targets = setup.targets(&[here()]);

    let outcomes = setup.install(&url, &targets).await;
    assert_eq!(outcomes.len(), 2);
    for outcome in &outcomes {
        assert!(
            matches!(
                outcome,
                Outcome::Failed(InstallError::Download(FileError::Hash { .. }))
            ),
            "{outcome:?}"
        );
    }
    for target in &targets {
        assert_eq!(version_of(&target.path), format!("svalbard {OLD}"));
        assert!(!previous_path(&target.path).exists());
        let mut tmp = target.path.as_os_str().to_owned();
        tmp.push(".tmp");
        assert!(!PathBuf::from(tmp).exists());
    }
}

#[tokio::test]
async fn rolls_back_a_build_that_does_not_answer_version() {
    let setup = Setup::new("rollback");
    let broken = b"#!/bin/sh\necho svalbard 1.0.0\n".as_slice();
    let url = setup.publish(&[(here(), broken)], &test_signing_key().unwrap());
    let targets = setup.targets(&[here()]);

    let outcomes = setup.install(&url, &targets).await;
    for outcome in &outcomes {
        assert!(
            matches!(outcome, Outcome::Failed(InstallError::Check { .. })),
            "{outcome:?}"
        );
    }
    for target in &targets {
        assert_eq!(version_of(&target.path), format!("svalbard {OLD}"));
        assert!(!previous_path(&target.path).exists());
    }
}
