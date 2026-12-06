//! `svalbard host --json` prints a `HostProfile` from the schema crate.

use std::process::Command;

use svalbard_schema::{Gpu, HostProfile, Platform};

const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/catalog/dist/catalog-free.json"
);

fn host_json(args: &[&str]) -> HostProfile {
    let output = Command::new(env!("CARGO_BIN_EXE_svalbard"))
        .args(["host", "--json"])
        .args(args)
        .output()
        .expect("svalbard runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("output parses as a HostProfile")
}

/// The GPU is given because CI runners have virtual display adapters of unknown vendors.
/// RAM and platform still come from detection.
#[test]
fn detected_machine_parses_as_a_host_profile() {
    let profile = host_json(&["--gpu", "none", "--vram-gb", "0"]);
    assert_eq!(profile.template, None);
    assert_eq!(
        Some(profile.platform),
        svalbard_core::host::platform(std::env::consts::OS, std::env::consts::ARCH)
    );
    assert!(profile.ram_gb > 0);
}

#[test]
fn template_with_overrides_parses_as_a_host_profile() {
    let profile = host_json(&[
        "--catalog",
        CATALOG,
        "--template",
        "rtx-16-32",
        "--id",
        "office",
        "--ram-gb",
        "64",
    ]);
    assert_eq!(
        profile,
        HostProfile {
            id: "office".to_owned(),
            template: Some("rtx-16-32".to_owned()),
            label: "RTX 16GB VRAM, 32GB RAM".to_owned(),
            platform: Platform::WindowsX64,
            ram_gb: 64,
            vram_gb: Some(16),
            unified_gb: None,
            gpu: Gpu::Nvidia,
        }
    );
}
