//! `svalbard-release`: signs the release manifest for a directory of `svalbard` builds and
//! verifies a signed one (`docs/contracts/release.md`). The release workflows of this repo and
//! the cloud repo call it.
//!
//! The directory holds one build per platform at `<platform>/svalbard` (`svalbard.exe` for
//! `windows-x64`), and `release.json` with `release.json.sig` next to them.

use std::path::{Path, PathBuf};

use anyhow::{Context, ensure};
use clap::{Parser, Subcommand};
use sha2::{Digest, Sha256};
use svalbard_core::update::Version;
use svalbard_schema::{KeyRing, Platform, ReleaseBuild, ReleaseManifest, Timestamp};

/// The env var holding the base64 32-byte Ed25519 seed that signs the manifest.
const KEY_ENV: &str = "RELEASE_SIGNING_KEY";

/// Sign and verify the svalbard release manifest.
#[derive(Parser)]
#[command(name = "svalbard-release", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write DIR/release.json and DIR/release.json.sig for the builds in DIR, signed with the
    /// seed in RELEASE_SIGNING_KEY.
    Sign {
        #[arg(long)]
        dir: PathBuf,
        /// Calver release version, such as 2026.12.1.
        #[arg(long)]
        version: Version,
        /// Builds are served at <URL>/<version>/<platform>/<file>.
        #[arg(long, value_name = "URL")]
        base_url: String,
        /// Fail unless all four platforms have a build.
        #[arg(long)]
        all_platforms: bool,
    },
    /// Check DIR/release.json against its signature and every build in DIR against it.
    Verify {
        #[arg(long)]
        dir: PathBuf,
        /// File with the base64 Ed25519 public key.
        #[arg(long, value_name = "FILE")]
        public_key: PathBuf,
    },
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Sign {
            dir,
            version,
            base_url,
            all_platforms,
        } => sign(&dir, version, &base_url, all_platforms),
        Command::Verify { dir, public_key } => verify(&dir, &public_key),
    }
}

fn sign(dir: &Path, version: Version, base_url: &str, all_platforms: bool) -> anyhow::Result<()> {
    let seed = std::env::var(KEY_ENV).with_context(|| format!("{KEY_ENV} is not set"))?;
    let key = svalbard_schema::signing_key_from_base64(&seed)
        .with_context(|| format!("reading the seed in {KEY_ENV}"))?;
    let base_url = base_url.trim_end_matches('/');

    let mut builds = Vec::new();
    let mut missing = Vec::new();
    for platform in Platform::ALL {
        let path = build_path(dir, platform);
        if !path.is_file() {
            missing.push(platform.as_str());
            continue;
        }
        let (size, sha256) = measure(&path)?;
        builds.push(ReleaseBuild {
            platform,
            url: format!("{base_url}/{}", relative_url(version, platform)),
            size,
            sha256,
        });
    }
    ensure!(!builds.is_empty(), "no svalbard build in {}", dir.display());
    if !missing.is_empty() {
        ensure!(!all_platforms, "no build for {}", missing.join(", "));
        eprintln!("warning: no build for {}", missing.join(", "));
    }

    let manifest = ReleaseManifest {
        schema: 1,
        version: version.to_string(),
        released_at: Timestamp::now(),
        builds,
    };
    let (json, signature) = svalbard_schema::sign_release(&manifest, &key)?;
    write(&dir.join("release.json"), &json)?;
    write(&dir.join("release.json.sig"), signature.as_bytes())?;
    println!("signed svalbard {version} for {}", platforms(&manifest));
    Ok(())
}

fn verify(dir: &Path, public_key: &Path) -> anyhow::Result<()> {
    let key = std::fs::read_to_string(public_key)
        .with_context(|| format!("reading {}", public_key.display()))?;
    let key = svalbard_schema::verifying_key_from_base64(&key)
        .with_context(|| format!("reading the public key in {}", public_key.display()))?;
    let mut ring = KeyRing::new();
    ring.insert("release", key);

    let json = read(&dir.join("release.json"))?;
    let signature = String::from_utf8(read(&dir.join("release.json.sig"))?)
        .context("release.json.sig is not text")?;
    let manifest = svalbard_schema::verify_release(&json, &signature, &ring)
        .context("release.json does not verify against the public key")?;
    let version: Version = manifest.version.parse()?;
    ensure!(!manifest.builds.is_empty(), "release.json lists no builds");

    for build in &manifest.builds {
        let platform = build.platform.as_str();
        let path = build_path(dir, build.platform);
        let (size, sha256) = measure(&path)?;
        ensure!(
            size == build.size,
            "{platform}: {} has {size} bytes, release.json says {}",
            path.display(),
            build.size
        );
        ensure!(
            sha256 == build.sha256,
            "{platform}: {} has sha256 {sha256}, release.json says {}",
            path.display(),
            build.sha256
        );
        let expected = format!("/{}", relative_url(version, build.platform));
        ensure!(
            build.url.ends_with(&expected),
            "{platform}: the url {} does not end in {expected}",
            build.url
        );
    }
    println!("svalbard {version}: {}", platforms(&manifest));
    Ok(())
}

fn file_name(platform: Platform) -> &'static str {
    match platform {
        Platform::WindowsX64 => "svalbard.exe",
        _ => "svalbard",
    }
}

fn build_path(dir: &Path, platform: Platform) -> PathBuf {
    dir.join(platform.as_str()).join(file_name(platform))
}

/// `<version>/<platform>/<file>`, the build's place below the base URL.
fn relative_url(version: Version, platform: Platform) -> String {
    format!("{version}/{}/{}", platform.as_str(), file_name(platform))
}

fn platforms(manifest: &ReleaseManifest) -> String {
    manifest
        .builds
        .iter()
        .map(|build| build.platform.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Size in bytes and lowercase hex sha256.
fn measure(path: &Path) -> anyhow::Result<(u64, String)> {
    let bytes = read(path)?;
    let sha256 = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((bytes.len() as u64, sha256))
}

fn read(path: &Path) -> anyhow::Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("reading {}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}
