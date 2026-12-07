//! The wizard driven by key events against the fixture server, without a terminal.
//!
//! `SVALBARD_SCREENSHOTS=<dir>` also writes every step as SVG in a dark and a light palette.

mod svg;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sha2::{Digest, Sha256};
use svalbard_core::host::{Detection, Vram};
use svalbard_core::storage::Volume;
use svalbard_core::sync::read_lock;
use svalbard_core::update::KeptReason;
use svalbard_fixtures::{FixtureServer, VALID_TEST_KEY};
use svalbard_schema::{Catalog, FileStatus, Gpu, Platform, Status as EntryStatus, Tier, Variants};
#[cfg(unix)]
use svalbard_schema::{Lock, Timestamp};

use super::app::Screen;
use super::license::Status;
use super::slots::offered;
use super::update::Phase;
use super::{App, Config, Worker, render};

/// Free entries of the fixture catalog that fit both templates.
const ENTRIES: [&str; 5] = [
    "qwen3.8-4b",
    "qwen3.8-27b",
    "whisper-small",
    "kokoro-82m",
    "wikipedia-en",
];

/// The `svalbard` binary next to this test binary. Cargo builds it for the integration tests.
fn svalbard_bin() -> PathBuf {
    let name = format!("svalbard{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file() && *path != exe)
        .expect("the svalbard binary is built, run `cargo test -p svalbard-cli`")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("svalbard-wizard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn config(server: &FixtureServer, dir: &Path) -> Config {
    Config {
        catalog_url: server.catalog_url(Tier::Free),
        catalog_url_given: true,
        api: server.api_url(),
        kit: None,
        config_dir: dir.join("config"),
        detection: Detection {
            hostname: Some("studio".to_owned()),
            os: "macos",
            arch: "aarch64",
            platform: Some(Platform::MacosArm64),
            ram_gb: Some(64),
            gpu: Some(Gpu::Apple),
            vram: Vram::None,
        },
        volumes: Vec::new(),
        client_build_bytes: 200_000,
        languages: vec!["en".to_owned()],
    }
}

struct Driver {
    app: App,
    worker: Worker,
}

impl Driver {
    fn new(config: Config) -> Self {
        let mut driver = Self {
            app: App::new(config),
            worker: Worker::new(Some(svalbard_bin())).unwrap(),
        };
        driver.settle(|app| app.signed().is_some());
        driver
    }

    fn press(&mut self, code: KeyCode) {
        self.app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.press(KeyCode::Char(c));
        }
    }

    /// Moves the slots cursor to `id` and toggles it.
    fn toggle(&mut self, id: &str) {
        let target = offered(&self.app.signed().unwrap().catalog)
            .iter()
            .position(|entry| entry.id == id)
            .unwrap();
        while self.app.slots.cursor > target {
            self.press(KeyCode::Up);
        }
        while self.app.slots.cursor < target {
            self.press(KeyCode::Down);
        }
        self.press(KeyCode::Char(' '));
    }

    /// Runs queued work and feeds its results back until `done` holds.
    fn settle(&mut self, done: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            for task in self.app.take_tasks() {
                self.worker.start(task);
            }
            if done(&self.app) {
                return;
            }
            assert!(Instant::now() < deadline, "the wizard did not settle");
            if let Some(msg) = self.worker.recv_timeout(Duration::from_millis(20)) {
                self.app.handle_msg(msg);
            }
        }
    }

    fn buffer(&self, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(&self.app, frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// Renders at 80x24 and 120x36, checks that both show `expected`, and writes the
    /// screenshots when asked to.
    fn check(&self, name: &str, expected: &[&str]) {
        for (width, height) in [(80, 24), (120, 36)] {
            let screen = text(&self.buffer(width, height));
            for needle in expected {
                assert!(
                    screen.contains(needle),
                    "{name} at {width}x{height} lacks {needle:?}:\n{screen}"
                );
            }
        }
        self.screenshot(name, 120, 36);
    }

    fn screenshot(&self, name: &str, width: u16, height: u16) {
        let Some(dir) = std::env::var_os("SVALBARD_SCREENSHOTS") else {
            return;
        };
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let buffer = self.buffer(width, height);
        for palette in [svg::DARK, svg::LIGHT] {
            let path = dir.join(format!("{name}-{}.svg", palette.name));
            std::fs::write(path, svg::render(&buffer, &palette)).unwrap();
        }
    }
}

fn text(buffer: &Buffer) -> String {
    let area = buffer.area;
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Both templates, an extra platform, a capacity override and a reserve, then `entries`.
fn plan_two_templates(driver: &mut Driver, kit: &Path, entries: &[&str]) {
    driver.press(KeyCode::Char(' '));
    driver.press(KeyCode::Down);
    driver.press(KeyCode::Char(' '));
    driver.press(KeyCode::Down);
    driver.press(KeyCode::Char(' '));
    let linux = Platform::ALL
        .iter()
        .position(|platform| *platform == Platform::LinuxX64)
        .unwrap();
    for _ in 0..=linux {
        driver.press(KeyCode::Down);
    }
    driver.press(KeyCode::Char(' '));
    driver.press(KeyCode::Enter);
    assert_eq!(driver.app.screen, Screen::Storage);

    driver.type_text(kit.to_str().unwrap());
    driver.press(KeyCode::Down);
    driver.type_text("1GB");
    driver.press(KeyCode::Down);
    driver.type_text("10MB");
    driver.press(KeyCode::Enter);
    assert_eq!(driver.app.screen, Screen::Slots);

    for id in entries {
        driver.toggle(id);
    }
    driver.press(KeyCode::Enter);
    assert_eq!(driver.app.screen, Screen::Review);
}

fn sync_and_verify(driver: &mut Driver) {
    driver.press(KeyCode::Enter);
    assert_eq!(driver.app.screen, Screen::Sync);
    driver.settle(|app| app.sync.as_ref().is_some_and(|sync| sync.finished()));
}

#[test]
fn a_first_time_user_builds_a_two_profile_kit() {
    let server = FixtureServer::start().unwrap();
    let dir = temp_dir("build");
    let kit = dir.join("kit");
    let mut driver = Driver::new(config(&server, &dir));
    plan_two_templates(&mut driver, &kit, &ENTRIES);
    sync_and_verify(&mut driver);

    assert!(driver.app.sync.as_ref().unwrap().is_valid());
    let lock = read_lock(&kit).unwrap();
    let profiles: Vec<&str> = lock.profiles.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(profiles, ["m-series-24", "rtx-16-32"]);
    assert_eq!(lock.selection.len(), ENTRIES.len());
    assert!(
        lock.files
            .iter()
            .all(|file| file.status == FileStatus::Present)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The lock without what differs between two kits built from the same choices.
#[cfg(unix)]
fn comparable(mut lock: Lock) -> Lock {
    lock.kit_id = String::new();
    lock.created_at = Timestamp::UNIX_EPOCH;
    lock.updated_at = Timestamp::UNIX_EPOCH;
    lock
}

#[cfg(unix)]
#[test]
fn the_review_commands_build_the_same_kit() {
    let server = FixtureServer::start().unwrap();
    let dir = temp_dir("commands");
    let kit = dir.join("kit");
    let mut driver = Driver::new(config(&server, &dir));
    plan_two_templates(&mut driver, &kit, &ENTRIES);
    let commands = driver.app.commands();
    sync_and_verify(&mut driver);

    let cli_kit = dir.join("cli-kit");
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let bin = svalbard_bin();
    for command in commands {
        let command = command.replace(kit.to_str().unwrap(), cli_kit.to_str().unwrap());
        let command = match command.strip_prefix("svalbard ") {
            Some(rest) => format!("{} {rest}", bin.display()),
            None => command,
        };
        let output = std::process::Command::new("sh")
            .args(["-c", &command])
            .current_dir(&work)
            .env("SVALBARD_CONFIG_DIR", dir.join("cli-config"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{command}\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert_eq!(
        comparable(read_lock(&cli_kit).unwrap()),
        comparable(read_lock(&kit).unwrap())
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_step_renders_at_80x24_and_120x36() {
    let server = FixtureServer::start().unwrap();
    let dir = temp_dir("render");
    let kit = dir.join("kit");
    let mut config = config(&server, &dir);
    config.volumes = vec![
        Volume {
            name: "Macintosh HD".to_owned(),
            mount_point: PathBuf::from("/"),
            file_system: "apfs".to_owned(),
            capacity_bytes: 994_662_584_320,
            free_bytes: 412_014_559_232,
            removable: false,
        },
        Volume {
            name: "SVALBARD".to_owned(),
            mount_point: PathBuf::from("/Volumes/SVALBARD"),
            file_system: "exfat".to_owned(),
            capacity_bytes: 1_000_202_043_392,
            free_bytes: 999_870_431_232,
            removable: true,
        },
    ];
    let mut driver = Driver::new(config);

    // This machine and one template.
    driver.press(KeyCode::Down);
    driver.press(KeyCode::Down);
    driver.press(KeyCode::Char(' '));
    driver.check("profiles", &["This machine", "studio", "rtx-16-32"]);
    driver.press(KeyCode::Enter);

    driver.type_text(kit.to_str().unwrap());
    driver.press(KeyCode::Down);
    driver.type_text("600KB");
    driver.check("storage", &["Kit folder", "/Volumes/SVALBARD"]);
    driver.press(KeyCode::Enter);

    for id in ["qwen3.8-4b", "whisper-small", "kokoro-82m", "wikipedia-en"] {
        driver.toggle(id);
    }
    driver.check(
        "slots",
        &["Qwen 3.8 4B", "does not fit", "a smaller variant fits"],
    );
    driver.screenshot("slots-80x24", 80, 24);
    driver.press(KeyCode::Enter);
    assert_eq!(
        driver.app.screen,
        Screen::Slots,
        "a plan with a misfit stays"
    );
    driver.press(KeyCode::Char(' '));
    driver.press(KeyCode::Enter);
    driver.check("review", &["svalbard plan", "svalbard host --json"]);

    driver.press(KeyCode::Char('L'));
    driver.type_text(VALID_TEST_KEY);
    driver.check("license", &["License key", "ok, the check symbol matches"]);
    driver.press(KeyCode::Esc);

    sync_and_verify(&mut driver);
    driver.check("sync", &["Synced", "Verified"]);
    driver.press(KeyCode::Enter);
    driver.check("kit", &["Kit at", "Verify every file offline"]);

    for (width, height) in [(79, 24), (80, 23)] {
        assert!(text(&driver.buffer(width, height)).contains("needs at least 80x24"));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn license_keys_are_checked_offline_before_activation() {
    let server = FixtureServer::start().unwrap();
    let dir = temp_dir("license");
    let mut driver = Driver::new(config(&server, &dir));
    driver.press(KeyCode::Char('L'));
    assert_eq!(driver.app.screen, Screen::License);

    // One symbol off: the check symbol catches it, nothing is sent.
    driver.type_text("SVAL-VA1D-TEST-0008");
    driver.press(KeyCode::Enter);
    assert!(driver.app.take_tasks().is_empty());
    assert!(matches!(driver.app.license.status, Status::Idle));
    assert!(!dir.join("config").exists());

    driver.press(KeyCode::Backspace);
    driver.type_text("7");
    driver.press(KeyCode::Enter);
    driver.settle(|app| !matches!(app.license.status, Status::Activating));
    assert!(
        matches!(&driver.app.license.status, Status::Done(label) if label == "studio"),
        "{}",
        text(&driver.buffer(120, 36))
    );
    assert!(dir.join("config/entitlement.json").is_file());
    assert!(driver.app.pro);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_wizard_uses_only_terminal_colors() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui");
    let banned = ["Rgb", "Indexed"].map(|variant| format!("Color::{variant}"));
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            for needle in &banned {
                assert!(
                    !source.contains(needle.as_str()),
                    "{} uses {needle}",
                    path.display()
                );
            }
        }
    }
}

/// Signs `catalog` with the test key and serves it in place of the free catalog.
fn publish(server: &FixtureServer, catalog: &Catalog) {
    let key = svalbard_fixtures::test_signing_key().unwrap();
    let (bytes, signature) = svalbard_schema::sign_catalog(catalog, &key).unwrap();
    server.publish("/catalog-free.json", bytes);
    server.publish("/catalog-free.json.sig", signature);
}

/// A synced kit, opened on its kit screen.
fn synced_kit(server: &FixtureServer, dir: &Path) -> (Driver, PathBuf) {
    let kit = dir.join("kit");
    let mut driver = Driver::new(config(server, dir));
    plan_two_templates(&mut driver, &kit, &ENTRIES);
    sync_and_verify(&mut driver);
    driver.press(KeyCode::Enter);
    assert_eq!(driver.app.screen, Screen::Kit);
    (driver, kit)
}

/// Runs "Check for updates", the first action of a complete kit, until it has an answer.
fn check_updates(driver: &mut Driver) {
    driver.press(KeyCode::Enter);
    assert_eq!(driver.app.screen, Screen::Update);
    driver.settle(|app| {
        app.update
            .as_ref()
            .is_some_and(|update| !matches!(update.phase, Phase::Checking))
    });
}

#[test]
fn an_update_shows_its_diff_and_applies_to_a_valid_kit() {
    let server = FixtureServer::start().unwrap();
    let dir = temp_dir("update");
    let (mut driver, kit) = synced_kit(&server, &dir);

    // A new revision with another build of kokoro-82m, and wikipedia-en gone upstream.
    let mut catalog = driver.app.signed().unwrap().catalog.clone();
    catalog.revision = "2026.12.07.1".into();
    for entry in &mut catalog.entries {
        match (&mut entry.variants, entry.id.as_str()) {
            (Variants::Hardware(variants), "kokoro-82m") => {
                for file in variants.iter_mut().flat_map(|variant| &mut variant.files) {
                    let body = vec![7u8; file.size as usize];
                    file.sha256 = Sha256::digest(&body)
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect();
                    server.publish(&file.url, body);
                }
            }
            (_, "wikipedia-en") => entry.status = EntryStatus::Vanished,
            _ => {}
        }
    }
    publish(&server, &catalog);
    check_updates(&mut driver);

    let diff = driver.app.update.as_ref().unwrap().diff().unwrap().clone();
    assert_eq!(diff.to_revision, "2026.12.07.1");
    assert!(diff.added.is_empty());
    assert!(!diff.changed.is_empty() && diff.changed.iter().all(|f| f.entry == "kokoro-82m"));
    assert!(
        diff.kept
            .iter()
            .any(|k| k.file.entry == "wikipedia-en" && k.reason == KeptReason::Vanished)
    );
    assert!(!diff.unchanged.is_empty());
    driver.check(
        "kit-update",
        &[
            "Changed: 2 files",
            "Kept:",
            "upstream",
            "To download: 2 files",
            "svalbard update --kit",
        ],
    );

    driver.press(KeyCode::Enter);
    assert_eq!(driver.app.screen, Screen::Sync);
    driver.settle(|app| app.sync.as_ref().is_some_and(|sync| sync.finished()));
    assert!(driver.app.sync.as_ref().unwrap().is_valid());
    let lock = read_lock(&kit).unwrap();
    assert_eq!(lock.catalog.revision, "2026.12.07.1");
    assert!(
        lock.files
            .iter()
            .any(|file| file.entry == "wikipedia-en" && file.status == FileStatus::Kept)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_catalog_for_a_newer_client_points_to_svalbard_update() {
    let server = FixtureServer::start().unwrap();
    let dir = temp_dir("update-client");
    let (mut driver, kit) = synced_kit(&server, &dir);
    let lock_before = std::fs::read(kit.join("svalbard.lock.json")).unwrap();
    let mut catalog = driver.app.signed().unwrap().catalog.clone();
    catalog.revision = "2026.12.07.1".into();
    catalog.minimum_client = "2099.1.0".into();
    publish(&server, &catalog);
    check_updates(&mut driver);

    let screen = text(&driver.buffer(200, 36));
    assert!(
        screen.contains("2099.1.0") && screen.contains("`svalbard update`"),
        "{screen}"
    );
    assert_eq!(
        std::fs::read(kit.join("svalbard.lock.json")).unwrap(),
        lock_before
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_pro_activation_plans_from_the_pro_catalog() {
    let server = FixtureServer::start().unwrap();
    let dir = temp_dir("pro");
    let mut config = config(&server, &dir);
    config.catalog_url_given = false;
    let mut driver = Driver::new(config);
    let has_osm = |app: &App| {
        offered(&app.signed().unwrap().catalog)
            .iter()
            .any(|entry| entry.id == "osm-at")
    };
    assert!(!has_osm(&driver.app));

    driver.press(KeyCode::Down);
    driver.press(KeyCode::Down);
    driver.press(KeyCode::Char(' '));
    driver.press(KeyCode::Char('L'));
    driver.type_text(VALID_TEST_KEY);
    driver.press(KeyCode::Enter);
    driver.settle(|app| app.signed().is_some_and(|s| s.catalog.tier == Tier::Pro));

    assert!(driver.app.pro && has_osm(&driver.app));
    assert!(driver.app.profiles.templates.iter().any(|on| *on));
    std::fs::remove_dir_all(&dir).unwrap();
}
