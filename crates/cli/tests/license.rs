//! `svalbard activate`, `deactivate` and `license` against the fixture licensing API.

use std::process::{Command, Output};

use svalbard_fixtures::{DEVICE_LIMIT, FixtureServer, VALID_TEST_KEY};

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

#[test]
fn a_full_license_lists_its_devices_and_frees_one_by_id() {
    let server = FixtureServer::start().unwrap();
    let api = server.api_url();
    let root = std::env::temp_dir().join(format!("svalbard-cli-limit-{}", std::process::id()));
    let activate = |name: &str| {
        let args = ["activate", VALID_TEST_KEY, "--label", name, "--api", &api];
        svalbard(&root.join(name), &args)
    };
    for n in 0..DEVICE_LIMIT {
        assert!(activate(&format!("device-{n}")).status.success());
    }
    let local = std::fs::read(root.join("device-0/license.json")).unwrap();
    let local: serde_json::Value = serde_json::from_slice(&local).unwrap();
    let lost = local["device_id"].as_str().unwrap();

    let refused = activate("new");
    assert!(!refused.status.success());
    let stderr = String::from_utf8_lossy(&refused.stderr);
    let listed = stderr
        .lines()
        .find(|line| line.contains(lost))
        .expect("the lost device is listed");
    assert!(
        listed.contains("device-0") && listed.contains("  20"),
        "{listed}"
    );
    let command = format!("svalbard deactivate --device <ID> --key {VALID_TEST_KEY} --api {api}");
    assert!(stderr.contains(&command), "{stderr}");

    let args = [
        "deactivate",
        "--device",
        lost,
        "--key",
        VALID_TEST_KEY,
        "--api",
        &api,
    ];
    let output = svalbard(&root.join("new"), &args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(activate("new").status.success());

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn license_shows_where_pro_comes_from() {
    let server = FixtureServer::start().unwrap();
    let api = server.api_url();
    let root = std::env::temp_dir().join(format!("svalbard-cli-status-{}", std::process::id()));
    let (config, other, kit) = (root.join("config"), root.join("other"), root.join("kit"));
    std::fs::create_dir_all(&kit).unwrap();
    let kit_arg = kit.to_str().unwrap();
    let status = |config: &std::path::Path| {
        let output = svalbard(config, &["license", "--kit", kit_arg]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    };

    assert_eq!(status(&config), "Pro is not active.\n");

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
    assert!(svalbard(&config, &activate).status.success());
    let local = std::fs::read(config.join("license.json")).unwrap();
    let local: serde_json::Value = serde_json::from_slice(&local).unwrap();
    let device = format!("Device: {} (CI)", local["device_id"].as_str().unwrap());

    let here = status(&config);
    assert!(here.contains("Pro is active, on this machine."), "{here}");
    assert!(here.contains(&device), "{here}");
    let elsewhere = status(&other);
    assert!(
        elsewhere.contains("Pro is active, from the kit."),
        "{elsewhere}"
    );
    assert!(elsewhere.contains(&device), "{elsewhere}");

    std::fs::remove_dir_all(&root).unwrap();
}
