//! `svalbard-release sign` and `verify` with the fixture test key: a round trip, a changed
//! binary, another signing key and a missing platform.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const VERSION: &str = "2026.12.1";
const BASE_URL: &str = "https://releases.example.test/";
const PLATFORMS: [&str; 4] = ["macos-arm64", "windows-x64", "linux-x64", "linux-arm64"];
/// Base64 of 32 bytes of 0x07, a seed that is not the fixture key.
const OTHER_SEED: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

fn keys() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/keys")
}

fn test_seed() -> String {
    std::fs::read_to_string(keys().join("test-signing.key")).unwrap()
}

fn file(platform: &str) -> &'static str {
    if platform == "windows-x64" {
        "svalbard.exe"
    } else {
        "svalbard"
    }
}

/// A fresh release dir with a fake build for each of `platforms`.
fn builds(name: &str, platforms: &[&str]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("release-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    for platform in platforms {
        std::fs::create_dir_all(dir.join(platform)).unwrap();
        std::fs::write(
            dir.join(platform).join(file(platform)),
            format!("svalbard {VERSION} for {platform}"),
        )
        .unwrap();
    }
    dir
}

fn sign(dir: &Path, seed: &str, all_platforms: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_svalbard-release"));
    command
        .env("RELEASE_SIGNING_KEY", seed)
        .args([
            "sign",
            "--version",
            VERSION,
            "--base-url",
            BASE_URL,
            "--dir",
        ])
        .arg(dir);
    if all_platforms {
        command.arg("--all-platforms");
    }
    command.output().unwrap()
}

fn verify(dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_svalbard-release"))
        .args(["verify", "--dir"])
        .arg(dir)
        .arg("--public-key")
        .arg(keys().join("test-signing.pub"))
        .output()
        .unwrap()
}

fn succeeds(output: Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

fn fails(output: Output) -> String {
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_signed_release_verifies() {
    let dir = builds("round-trip", &PLATFORMS);
    succeeds(sign(&dir, &test_seed(), true));

    let stdout = succeeds(verify(&dir));
    assert!(stdout.contains(VERSION), "{stdout}");
    for platform in PLATFORMS {
        assert!(stdout.contains(platform), "{stdout}");
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("release.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["builds"][1]["url"],
        "https://releases.example.test/2026.12.1/windows-x64/svalbard.exe"
    );
}

#[test]
fn a_changed_binary_fails_verify() {
    let dir = builds("changed", &PLATFORMS);
    succeeds(sign(&dir, &test_seed(), true));
    std::fs::write(dir.join("linux-x64/svalbard"), "tampered").unwrap();

    let stderr = fails(verify(&dir));
    assert!(stderr.contains("linux-x64"), "{stderr}");
}

#[test]
fn a_manifest_signed_with_another_key_fails_verify() {
    let dir = builds("other-key", &PLATFORMS);
    succeeds(sign(&dir, OTHER_SEED, true));

    let stderr = fails(verify(&dir));
    assert!(stderr.contains("does not verify"), "{stderr}");
}

#[test]
fn a_missing_platform_fails_all_platforms() {
    let dir = builds("missing", &PLATFORMS[..3]);

    let stderr = fails(sign(&dir, &test_seed(), true));
    assert!(stderr.contains("linux-arm64"), "{stderr}");
    assert!(!dir.join("release.json").exists());

    succeeds(sign(&dir, &test_seed(), false));
    succeeds(verify(&dir));
}
