//! `svalbard sync` killed mid-file resumes on the next run, and `svalbard verify` passes
//! with the server gone.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use svalbard_fixtures::{Fault, FixtureServer};
use svalbard_schema::{
    Catalog, CatalogRef, ClientInfo, FileStatus, Lock, LockedFile, Platform, Storage, Tier,
    Timestamp,
};

const BIG: &str = "library/wikipedia-en/nopic/wikipedia_en_all_nopic_2026-11.zim";
const MODEL: &str = "models/chat/qwen3.8-4b/q4-k-m/qwen3.8-4b-q4_k_m.gguf";

fn svalbard() -> Command {
    Command::new(env!("CARGO_BIN_EXE_svalbard"))
}

fn run(command: &mut Command) -> Output {
    let output = command.output().expect("svalbard runs");
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn plan(catalog: &Catalog, paths: &[&str]) -> Lock {
    let now = Timestamp::now();
    Lock {
        lock_version: 1,
        kit_id: "cli-test".into(),
        created_at: now,
        updated_at: now,
        catalog: CatalogRef {
            tier: Tier::Free,
            revision: catalog.revision.clone(),
        },
        storage: Storage {
            capacity_bytes: 1_000_000_000,
            reserve_bytes: 20_000_000,
        },
        profiles: vec![],
        languages: vec!["en".into()],
        selection: vec![],
        files: catalog
            .kit_files()
            .filter(|file| paths.contains(&file.path().as_str()))
            .map(|file| LockedFile {
                path: file.path(),
                entry: file.entry.id.clone(),
                variant: file.variant.to_owned(),
                size: file.file.size,
                sha256: file.file.sha256.clone(),
                status: FileStatus::Pending,
            })
            .collect(),
        client: ClientInfo {
            version: "2026.12.0".into(),
            platforms: vec![Platform::MacosArm64],
        },
    }
}

/// Reads each size through `fs::metadata`: on Windows, `DirEntry::metadata` returns the size
/// cached in the directory, which lags behind a file still open for writing.
fn partial_len(kit: &Path) -> u64 {
    std::fs::read_dir(kit.join(".svalbard/partial"))
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| std::fs::metadata(entry.path()).map_or(0, |meta| meta.len()))
                .sum()
        })
        .unwrap_or(0)
}

#[test]
fn a_killed_sync_resumes_and_the_kit_verifies_offline() {
    let server = FixtureServer::start().unwrap();
    let catalog_url = server.catalog_url(Tier::Free);
    let catalog = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(svalbard_core::catalog::fetch(
            &reqwest::Client::new(),
            &catalog_url,
        ))
        .unwrap()
        .catalog;
    let big_url = catalog
        .kit_files()
        .find(|file| file.path() == BIG)
        .unwrap()
        .file
        .url
        .clone();

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-sync");
    let _ = std::fs::remove_dir_all(&dir);
    let kit = dir.join("kit");
    std::fs::create_dir_all(&dir).unwrap();
    let plan_path = dir.join("plan.json");
    std::fs::write(
        &plan_path,
        serde_json::to_vec(&plan(&catalog, &[BIG, MODEL])).unwrap(),
    )
    .unwrap();

    // 256 KiB at 32 KiB/s takes 8 s: kill the sync once part of it is on disk.
    server.inject(
        &big_url,
        Fault::Slow {
            bytes_per_sec: 32 * 1024,
        },
    );
    let mut child = svalbard()
        .args(["sync", "--kit"])
        .arg(&kit)
        .arg("--plan")
        .arg(&plan_path)
        .args(["--catalog-url", &catalog_url])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while partial_len(&kit) < 64 * 1024 {
        assert!(Instant::now() < deadline, "no partial file appeared");
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let cut_at = partial_len(&kit);
    assert!(cut_at > 0 && cut_at < 256 * 1024, "{cut_at}");
    assert!(
        kit.join(MODEL).is_file(),
        "the small file finished before the kill"
    );

    server.clear(&big_url);
    let output = run(svalbard().args(["sync", "--kit"]).arg(&kit));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(&format!("resuming {BIG}")), "{stdout}");
    assert_eq!(partial_len(&kit), 0);

    // Verify reads only the drive: the server is gone.
    drop(server);
    let output = run(svalbard().args(["verify", "--kit"]).arg(&kit));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("2 files ok"), "{stdout}");

    // `host --catalog` reads the verified catalog the sync cached on the kit.
    run(svalbard()
        .args(["host", "--json", "--template", "m-series-24", "--catalog"])
        .arg(kit.join(".svalbard/catalog-free.json")));
}
