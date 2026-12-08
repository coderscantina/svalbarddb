//! `svalbard plan` without a catalog gets the Pro one from the licensing API.

use std::path::PathBuf;
use std::process::{Command, Output};

use svalbard_fixtures::{FixtureServer, VALID_TEST_KEY};
use svalbard_schema::{Lock, Tier};

fn run(command: &mut Command) -> Output {
    let output = command.output().expect("svalbard runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn a_pro_machine_plans_from_the_catalog_of_the_licensing_api() {
    let server = FixtureServer::start().unwrap();
    let config: PathBuf = [env!("CARGO_TARGET_TMPDIR"), "plan-pro"].iter().collect();
    let _ = std::fs::remove_dir_all(&config);
    let svalbard = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_svalbard"));
        command.env("SVALBARD_CONFIG_DIR", &config);
        command
    };
    run(svalbard().args(["activate", VALID_TEST_KEY, "--api", &server.api_url()]));

    // `osm-at` is only in the Pro catalog.
    let output = run(svalbard()
        .args(["plan", "osm-at", "--api", &server.api_url()])
        .args(["--template", "m-series-24", "--capacity", "1TB", "--json"]));
    let lock: Lock = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(lock.catalog.tier, Tier::Pro);
    assert!(lock.files.iter().any(|file| file.entry == "osm-at"));
}
