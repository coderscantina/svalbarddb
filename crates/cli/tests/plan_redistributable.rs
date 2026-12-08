//! `svalbard plan --redistributable-only` against the Pro fixture catalog.

use std::path::PathBuf;
use std::process::{Command, Output};

use svalbard_fixtures::{FixtureServer, VALID_TEST_KEY};

const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/catalog/dist/catalog-pro.json"
);

/// Runs `svalbard plan` as a Pro machine: the key is activated in a fresh config dir.
fn plan(name: &str, entry: &str) -> Output {
    let server = FixtureServer::start().unwrap();
    let config: PathBuf = [env!("CARGO_TARGET_TMPDIR"), name].iter().collect();
    let _ = std::fs::remove_dir_all(&config);
    let svalbard = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_svalbard"));
        command.env("SVALBARD_CONFIG_DIR", &config);
        command
    };
    let activated = svalbard()
        .args(["activate", VALID_TEST_KEY, "--api", &server.api_url()])
        .output()
        .unwrap();
    assert!(
        activated.status.success(),
        "{}",
        String::from_utf8_lossy(&activated.stderr)
    );
    svalbard()
        .args(["plan", entry, "--catalog", CATALOG])
        .args(["--template", "m-series-24", "--capacity", "1TB"])
        .args(["--redistributable-only", "--json"])
        .output()
        .unwrap()
}

#[test]
fn refuses_an_entry_that_is_not_redistributable() {
    let output = plan("plan-refused", "minimax-music-3-small");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("minimax-music-3-small"));
}

#[test]
fn refuses_the_uncensored_image_model() {
    let output = plan("plan-uncensored", "chroma1-hd");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("chroma1-hd"));
}

#[test]
fn passes_a_redistributable_selection() {
    let output = plan("plan-passed", "qwen3.8-4b");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.stdout.is_empty());
}
