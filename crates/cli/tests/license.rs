//! `svalbard activate` and `deactivate` against the fixture licensing API.

use std::process::{Command, Output};

use svalbard_fixtures::{FixtureServer, VALID_TEST_KEY};

fn svalbard(config: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_svalbard"))
        .env("SVALBARD_CONFIG_DIR", config)
        .args(args)
        .output()
        .expect("svalbard runs")
}

#[test]
fn activates_onto_the_kit_and_deactivates() {
    let server = FixtureServer::start().unwrap();
    let api = server.api_url();
    let root = std::env::temp_dir().join(format!("svalbard-cli-license-{}", std::process::id()));
    let (config, kit) = (root.join("config"), root.join("kit"));
    std::fs::create_dir_all(&kit).unwrap();
    let kit_arg = kit.to_str().unwrap();

    let activate = [
        "activate",
        VALID_TEST_KEY,
        "--label",
        "CI",
        "--kit",
        kit_arg,
        "--api",
        &api,
    ];
    let output = svalbard(&config, &activate);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(config.join("entitlement.json").exists());
    assert!(kit.join(".svalbard/entitlement.json").exists());

    let output = svalbard(&config, &["deactivate", "--kit", kit_arg, "--api", &api]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!config.join("entitlement.json").exists());
    assert!(!kit.join(".svalbard/entitlement.json").exists());

    std::fs::remove_dir_all(&root).unwrap();
}
