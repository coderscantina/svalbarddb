//! Sync writes `START.html` and `start/` scripts on Pro kits and launch lines in a free kit's
//! README, and `svalbard launch` unpacks a fixture runner once and starts it offline.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use svalbard_core::plan::{self, Input};
use svalbard_fixtures::FixtureServer;
use svalbard_schema::{Catalog, Gpu, HostProfile, Platform, Selection, Storage, Tier, Timestamp};

fn svalbard() -> Command {
    Command::new(env!("CARGO_BIN_EXE_svalbard"))
}

fn succeeds(command: &mut Command) -> Output {
    let output = command.output().expect("the command runs");
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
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

fn this_platform() -> Platform {
    svalbard_core::host::platform(std::env::consts::OS, std::env::consts::ARCH)
        .expect("tests run on a supported platform")
}

/// A kit dir with `entries` planned for a small CPU-only machine of this platform, synced
/// from the fixture server.
fn synced_kit(
    name: &str,
    server: &FixtureServer,
    tier: Tier,
    entries: &[&str],
    extra_platforms: &[Platform],
) -> PathBuf {
    let catalog = served(server, tier);
    let profiles = [HostProfile {
        id: "small".into(),
        template: None,
        label: "Small machine".into(),
        platform: this_platform(),
        ram_gb: 8,
        vram_gb: None,
        unified_gb: None,
        gpu: Gpu::None,
    }];
    let selection: Vec<Selection> = entries
        .iter()
        .map(|id| Selection {
            slot: catalog
                .entries
                .iter()
                .find(|entry| entry.id == *id)
                .unwrap()
                .slot,
            entry: (*id).to_owned(),
            variant: None,
        })
        .collect();
    let languages = vec!["en".to_owned()];
    let input = Input {
        catalog: &catalog,
        profiles: &profiles,
        extra_platforms,
        storage: Storage {
            capacity_bytes: 1_000_000_000,
            reserve_bytes: 0,
        },
        selection: &selection,
        languages: &languages,
        pro: tier == Tier::Pro,
        client_build_bytes: 0,
    };
    let planned = plan::plan(&input);
    assert!(planned.is_complete(), "{:?}", planned.items);
    let lock = planned.lock(&input, name.into(), Timestamp::now(), "2026.12.0".into());

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-launch-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let plan_path = dir.join("plan.json");
    std::fs::write(&plan_path, serde_json::to_vec(&lock).unwrap()).unwrap();
    let kit = dir.join("kit");
    succeeds(
        svalbard()
            .args(["sync", "--kit"])
            .arg(&kit)
            .arg("--plan")
            .arg(&plan_path)
            .args(["--catalog-url", &server.catalog_url(tier)]),
    );
    kit
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[cfg(unix)]
#[test]
fn a_pro_kit_gets_a_start_page_and_scripts_and_launches_offline() {
    use std::os::unix::fs::PermissionsExt;

    let host = this_platform();
    let other_unix = if host == Platform::MacosArm64 {
        Platform::LinuxX64
    } else {
        Platform::MacosArm64
    };
    let server = FixtureServer::start().unwrap();
    let kit = synced_kit(
        "pro",
        &server,
        Tier::Pro,
        &["wikipedia-en", "ghidra"],
        &[Platform::WindowsX64, other_unix],
    );

    let page = read(&kit.join("START.html"));
    for expected in [
        "<h3>Wikipedia (English) <span class=\"muted\">wikipedia-en</span></h3>",
        &format!(
            "<code>./bin/{}/svalbard launch wikipedia-en</code>",
            host.as_str()
        ),
        "<code>bin\\windows-x64\\svalbard.exe launch wikipedia-en</code>",
        "<td>Kiwix 2.4.1</td>",
        "<a href=\"LICENSES/wikipedia-en.txt\">",
        "<h2>Tools</h2>",
        "<a href=\"start/windows-x64/tool-ghidra.cmd\">",
    ] {
        assert!(page.contains(expected), "{expected} not in {page}");
    }
    assert!(!page.contains("src=\"http"), "{page}");

    for platform in [host, other_unix, Platform::WindowsX64] {
        let ext = if platform == Platform::WindowsX64 {
            "cmd"
        } else {
            "sh"
        };
        for name in ["library-wikipedia-en", "tool-ghidra"] {
            let script = kit.join(format!("start/{}/{name}.{ext}", platform.as_str()));
            let text = read(&script);
            assert!(text.contains(platform.as_str()), "{text}");
        }
    }
    let script = kit.join(format!("start/{}/library-wikipedia-en.sh", host.as_str()));
    assert_eq!(
        std::fs::metadata(&script).unwrap().permissions().mode() & 0o111,
        0o111
    );
    assert!(read(&script).contains(&format!(
        "exec \"$kit/bin/{}/svalbard\" launch --kit \"$kit\" wikipedia-en -- \"$@\"",
        host.as_str()
    )));

    // A script for an entry no longer on the kit goes on the next sync.
    let stale = kit.join(format!("start/{}/chat-gone.sh", host.as_str()));
    std::fs::write(&stale, "").unwrap();
    succeeds(svalbard().args(["sync", "--kit"]).arg(&kit));
    assert!(!stale.exists());

    // The rest needs no network.
    drop(server);
    let cache = kit.with_file_name("cache");
    let zim = kit.join("library/wikipedia-en/nopic/wikipedia_en_all_nopic_2026-11.zim");
    let started = format!("fixture kiwix-serve --port 8090 {}\n", zim.display());

    let output = succeeds(
        svalbard()
            .env("SVALBARD_CACHE_DIR", &cache)
            .args(["launch", "wikipedia-en", "--dry-run", "--kit"])
            .arg(&kit),
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("open     http://127.0.0.1:8090/"),
        "{stdout}"
    );

    // `true` stands in for the browser, should anything answer on the fixture's port.
    let output = succeeds(
        svalbard()
            .env("SVALBARD_CACHE_DIR", &cache)
            .env("BROWSER", "true")
            .args(["launch", "wikipedia-en", "--kit"])
            .arg(&kit),
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("fixture kiwix-serve --version\n{started}")
    );

    // The start script runs the kit's own svalbard, and the runner is not unpacked again.
    let unpacked = cache.join(format!("runners/{}/kiwix/2.4.1", host.as_str()));
    std::fs::write(unpacked.join("left-by-test"), "").unwrap();
    // Arguments to the script reach the runner after the catalog's.
    let output = succeeds(
        Command::new(&script)
            .arg("--verbose")
            .env("SVALBARD_CACHE_DIR", &cache)
            .env("BROWSER", "true"),
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        started.replace('\n', " --verbose\n")
    );
    assert!(unpacked.join("left-by-test").exists());
    let second_archive = format!("share/kiwix-tools-3.7.0-{}.tar.gz.txt", host.as_str());
    assert!(unpacked.join(second_archive).exists());

    let output = succeeds(
        svalbard()
            .env("SVALBARD_CACHE_DIR", &cache)
            .args(["launch", "ghidra", "--dry-run", "--kit"])
            .arg(&kit),
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("not unpacked yet"), "{stdout}");
    assert!(
        !cache
            .join(format!("runners/{}/ghidra", host.as_str()))
            .exists()
    );
}

#[test]
fn a_free_kit_lists_launch_commands_in_its_readme() {
    let server = FixtureServer::start().unwrap();
    let kit = synced_kit("free", &server, Tier::Free, &["wikipedia-en"], &[]);
    let readme = read(&kit.join("README.txt"));
    assert!(readme.contains("svalbard launch wikipedia-en"), "{readme}");
    assert!(!kit.join("START.html").exists());
    assert!(!kit.join("start").exists());
}
