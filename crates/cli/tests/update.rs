//! `svalbard update` and `svalbard prune` against the fixture server: an unchanged kit, a
//! vanished entry, a catalog for a newer client, and Pro kits with the drive's token.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use svalbard_fixtures::{FixtureServer, REVOKED_TEST_KEY, TEST_KEY_ID, VALID_TEST_KEY};
use svalbard_schema::{
    Catalog, CatalogRef, ClientInfo, Entitlement, FileStatus, Gpu, HostProfile, LicenseKey, Lock,
    Platform, Selection, Slot, Status, Storage, Tier, Timestamp,
};

/// A kit directory with an empty config dir, its lock selecting entries but holding no
/// files yet, and a fixture server.
struct Kit {
    server: FixtureServer,
    dir: PathBuf,
    kit: PathBuf,
    tier: Tier,
}

impl Kit {
    fn new(name: &str, tier: Tier, selection: &[(Slot, &str)]) -> Self {
        let server = FixtureServer::start().unwrap();
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-update-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        let kit = dir.join("kit");
        std::fs::create_dir_all(&kit).unwrap();
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let now = Timestamp::now();
        let lock = Lock {
            lock_version: 1,
            kit_id: "cli-update".into(),
            created_at: now,
            updated_at: now,
            catalog: CatalogRef {
                tier,
                revision: served(&server, tier).revision,
            },
            storage: Storage {
                capacity_bytes: 1_000_000_000,
                reserve_bytes: 20_000_000,
            },
            profiles: vec![HostProfile {
                id: "mac".into(),
                template: Some("m-series-24".into()),
                label: "Mac".into(),
                platform: Platform::MacosArm64,
                ram_gb: 24,
                vram_gb: None,
                unified_gb: Some(24),
                gpu: Gpu::Apple,
            }],
            languages: vec!["en".into()],
            selection: selection
                .iter()
                .map(|(slot, entry)| Selection {
                    slot: *slot,
                    entry: (*entry).into(),
                })
                .collect(),
            files: vec![],
            client: ClientInfo {
                version: "2026.12.0".into(),
                platforms: vec![Platform::MacosArm64],
            },
        };
        std::fs::write(
            kit.join("svalbard.lock.json"),
            serde_json::to_vec(&lock).unwrap(),
        )
        .unwrap();
        Self {
            server,
            dir,
            kit,
            tier,
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_svalbard"));
        command
            .env("SVALBARD_CONFIG_DIR", self.dir.join("config"))
            .args(args)
            .arg("--kit")
            .arg(&self.kit);
        command
    }

    /// `svalbard update` against this server. Free kits get the catalog URL, Pro kits ask
    /// the fake licensing API.
    fn update(&self) -> Output {
        let release_url = format!("{}/release.json", self.server.base_url());
        let mut command = self.command(&["update", "--release-url", &release_url]);
        command.args(["--api", &self.server.api_url()]);
        if self.tier == Tier::Free {
            command.args(["--catalog-url", &self.server.catalog_url(Tier::Free)]);
        }
        command.output().unwrap()
    }

    /// Signs `catalog` as a new revision and serves it in place of the free catalog.
    fn publish(&self, mut catalog: Catalog, revision: &str) {
        catalog.revision = revision.into();
        let key = svalbard_fixtures::test_signing_key().unwrap();
        let (bytes, signature) = svalbard_schema::sign_catalog(&catalog, &key).unwrap();
        self.server.publish("/catalog-free.json", bytes);
        self.server.publish("/catalog-free.json.sig", signature);
    }

    fn lock(&self) -> Lock {
        serde_json::from_slice(&std::fs::read(self.kit.join("svalbard.lock.json")).unwrap())
            .unwrap()
    }
}

fn served(server: &FixtureServer, tier: Tier) -> Catalog {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(svalbard_core::catalog::fetch(
            &reqwest::Client::new(),
            &server.catalog_url(tier),
        ))
        .unwrap()
        .catalog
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

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[test]
fn an_unchanged_kit_updates_in_well_under_5_s() {
    let kit = Kit::new(
        "unchanged",
        Tier::Free,
        &[(Slot::Chat, "qwen3.8-4b"), (Slot::Library, "wikipedia-en")],
    );
    succeeds(kit.update());

    let started = Instant::now();
    let stdout = succeeds(kit.update());
    let elapsed = started.elapsed();

    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    assert!(stdout.contains("To download: 0 files"), "{stdout}");
    assert!(stdout.contains("Downloaded 0 files"), "{stdout}");
}

#[test]
fn a_vanished_entry_is_kept_until_pruned() {
    let kit = Kit::new(
        "vanished",
        Tier::Free,
        &[(Slot::Chat, "qwen3.8-4b"), (Slot::Library, "wikipedia-en")],
    );
    succeeds(kit.update());
    let mut catalog = served(&kit.server, Tier::Free);
    for entry in &mut catalog.entries {
        if entry.id == "wikipedia-en" {
            entry.status = Status::Vanished;
        }
    }
    kit.publish(catalog, "2026.12.07.1");

    let stdout = succeeds(kit.update());
    let zim = kit
        .lock()
        .files
        .into_iter()
        .find(|file| file.entry == "wikipedia-en")
        .unwrap();
    assert!(
        stdout.contains(&zim.path) && stdout.contains("kept, no longer available upstream"),
        "{stdout}"
    );
    assert_eq!(zim.status, FileStatus::Kept);
    assert!(kit.kit.join(&zim.path).is_file());

    let listed = succeeds(kit.command(&["prune"]).output().unwrap());
    assert!(
        listed.contains(&zim.path) && listed.contains("--yes"),
        "{listed}"
    );
    assert!(kit.kit.join(&zim.path).is_file());

    succeeds(kit.command(&["prune", "--yes"]).output().unwrap());
    let lock = kit.lock();
    assert!(
        lock.files
            .iter()
            .all(|file| file.status != FileStatus::Kept)
    );
    assert!(!kit.kit.join("library/wikipedia-en").exists());
    for file in &lock.files {
        assert!(kit.kit.join(&file.path).is_file(), "{}", file.path);
    }
}

#[test]
fn a_catalog_for_a_newer_client_changes_nothing() {
    let kit = Kit::new("minimum-client", Tier::Free, &[(Slot::Chat, "qwen3.8-4b")]);
    succeeds(kit.update());
    let cache = kit.kit.join(".svalbard/catalog-free.json");
    let (lock_before, cache_before) = (read(&kit.kit.join("svalbard.lock.json")), read(&cache));
    let mut catalog = served(&kit.server, Tier::Free);
    catalog.minimum_client = "2099.1.0".into();
    kit.publish(catalog, "2026.12.07.1");

    let stderr = fails(kit.update());

    assert!(
        stderr.contains("2099.1.0") && stderr.contains(env!("CARGO_PKG_VERSION")),
        "{stderr}"
    );
    assert_eq!(read(&kit.kit.join("svalbard.lock.json")), lock_before);
    assert_eq!(read(&cache), cache_before);
}

#[test]
fn a_pro_kit_updates_with_only_the_drive_token() {
    let kit = Kit::new("pro", Tier::Pro, &[(Slot::Library, "osm-at")]);
    // Activate on another machine, which copies the token onto the kit.
    let other = kit.dir.join("other-config");
    let activate = Command::new(env!("CARGO_BIN_EXE_svalbard"))
        .env("SVALBARD_CONFIG_DIR", &other)
        .args(["activate", VALID_TEST_KEY, "--label", "Other", "--api"])
        .arg(kit.server.api_url())
        .arg("--kit")
        .arg(&kit.kit)
        .output()
        .unwrap();
    succeeds(activate);

    let hits = |path| kit.server.hits(path);
    let before = (hits("/catalog-pro.json"), hits("/catalog-pro.json.sig"));

    let stdout = succeeds(kit.update());

    let after = (hits("/catalog-pro.json"), hits("/catalog-pro.json.sig"));
    assert_eq!(after, (before.0 + 1, before.1 + 1), "{stdout}");
    let lock = kit.lock();
    assert!(
        lock.files
            .iter()
            .any(|file| file.entry == "osm-at" && file.status == FileStatus::Present),
        "{stdout}"
    );
}

#[test]
fn a_revoked_pro_token_is_refused() {
    let kit = Kit::new("revoked", Tier::Pro, &[(Slot::Library, "osm-at")]);
    let entitlement = Entitlement {
        v: 1,
        license_hash: LicenseKey::parse(REVOKED_TEST_KEY).unwrap().hash(),
        tier: Tier::Pro,
        plan: svalbard_schema::Plan::Lifetime,
        device_id: "6f9619ff-8b86-d011-b42d-00c04fc964ff".into(),
        device_label: "Revoked".into(),
        issued_at: Timestamp::now(),
        expires_at: None,
        key_id: TEST_KEY_ID.into(),
    };
    let token = svalbard_schema::sign_entitlement(
        &entitlement,
        &svalbard_fixtures::test_signing_key().unwrap(),
    )
    .unwrap();
    std::fs::create_dir_all(kit.kit.join(".svalbard")).unwrap();
    std::fs::write(
        kit.kit.join(".svalbard/entitlement.json"),
        serde_json::to_vec(&token).unwrap(),
    )
    .unwrap();
    let lock_before = read(&kit.kit.join("svalbard.lock.json"));
    let hits_before = kit.server.hits("/catalog-pro.json");

    let stderr = fails(kit.update());

    assert!(stderr.contains("revoked"), "{stderr}");
    assert_eq!(kit.server.hits("/catalog-pro.json"), hits_before);
    assert_eq!(read(&kit.kit.join("svalbard.lock.json")), lock_before);
}
