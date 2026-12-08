//! Update against new catalog revisions on the fixture server: what the diff reports, what
//! the sync then downloads, and the space kept files still take.

mod common;

use std::sync::Arc;

use common::Setup;
use sha2::{Digest, Sha256};
use svalbard_core::sync::{self, Options};
use svalbard_core::update::{self, Diff, KeptEntry, KeptReason, Source};
use svalbard_fixtures::test_signing_key;
use svalbard_schema::{
    Catalog, FileStatus, Gpu, HostProfile, Lock, Platform, Selection, Slot, Status, Storage, Tier,
};

/// A lock for the m-series-24 template that selects `entries` and holds no files yet.
fn selecting(setup: &Setup, entries: &[(Slot, &str)]) -> Lock {
    let mut lock = setup.plan(&[]);
    lock.profiles = vec![HostProfile {
        id: "mac".into(),
        template: Some("m-series-24".into()),
        label: "Mac".into(),
        platform: Platform::MacosArm64,
        ram_gb: 24,
        vram_gb: None,
        unified_gb: Some(24),
        gpu: Gpu::Apple,
    }];
    lock.selection = entries
        .iter()
        .map(|(slot, entry)| Selection {
            slot: *slot,
            entry: (*entry).into(),
            variant: None,
        })
        .collect();
    lock
}

/// A kit for the m-series-24 template that selects `entries`, filled from the served catalog.
async fn filled_kit(setup: &Setup, entries: &[(Slot, &str)]) -> Lock {
    let lock = selecting(setup, entries);
    sync::apply_plan(&setup.kit, lock.clone()).unwrap();
    let diff = update::diff(&lock, &setup.catalog, false, 0);
    update_kit(setup, &diff, &setup.catalog).await;
    sync::read_lock(&setup.kit).unwrap()
}

/// Signs `catalog` as a new revision and serves it in place of the free catalog.
fn publish(setup: &Setup, catalog: &mut Catalog, revision: &str) {
    catalog.revision = revision.into();
    let (bytes, signature) =
        svalbard_schema::sign_catalog(catalog, &test_signing_key().unwrap()).unwrap();
    setup.server.publish("/catalog-free.json", bytes);
    setup.server.publish("/catalog-free.json.sig", signature);
}

async fn fetch(setup: &Setup) -> Catalog {
    let config_dir = setup.kit.join("no-config");
    let source = Source {
        catalog_url: Some(&setup.server.catalog_url(Tier::Free)),
        api_url: &setup.server.api_url(),
        config_dir: &config_dir,
    };
    update::fetch_catalog(&reqwest::Client::new(), &setup.kit, Tier::Free, &source)
        .await
        .unwrap()
        .catalog
}

async fn update_kit(setup: &Setup, diff: &Diff, catalog: &Catalog) -> sync::Report {
    update::apply(&setup.kit, diff).unwrap();
    let report = sync::sync(&setup.kit, catalog, &Options::default(), Arc::new(|_| {}))
        .await
        .unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    report
}

#[tokio::test]
async fn a_new_file_version_is_the_only_download() {
    let setup = Setup::new("update-changed").await;
    let old = filled_kit(
        &setup,
        &[(Slot::Chat, "qwen3.8-4b"), (Slot::Library, "wikipedia-en")],
    )
    .await;
    let model = old
        .files
        .iter()
        .find(|file| file.entry == "qwen3.8-4b")
        .unwrap()
        .clone();

    let blob = b"qwen3.8-4b, a newer quantization".to_vec();
    let sha256: String = Sha256::digest(&blob)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    setup.server.publish("/files/v2/model.gguf", blob.clone());
    let mut catalog = setup.catalog.clone();
    let file = catalog
        .kit_files()
        .find(|file| file.path() == model.path)
        .map(|file| file.file.url.clone())
        .unwrap();
    for entry in &mut catalog.entries {
        if let svalbard_schema::Variants::Hardware(variants) = &mut entry.variants {
            for found in variants.iter_mut().flat_map(|v| &mut v.files) {
                if found.url == file {
                    found.url = format!("{}/files/v2/model.gguf", setup.server.base_url());
                    found.size = blob.len() as u64;
                    found.sha256 = sha256.clone();
                }
            }
        }
    }
    publish(&setup, &mut catalog, "2026.12.07.1");
    let catalog = fetch(&setup).await;

    let diff = update::diff(&old, &catalog, false, 0);
    assert_eq!(
        (diff.from_revision.as_str(), diff.to_revision.as_str()),
        ("2026.12.06.1", "2026.12.07.1")
    );
    assert!(diff.added.is_empty() && diff.kept.is_empty());
    assert_eq!(
        diff.changed
            .iter()
            .map(|f| f.path.as_str())
            .collect::<Vec<_>>(),
        [model.path.as_str()]
    );
    assert_eq!(diff.unchanged.len(), old.files.len() - 1);
    assert_eq!(diff.download_bytes(), blob.len() as u64);

    let report = update_kit(&setup, &diff, &catalog).await;
    assert_eq!(report.downloaded, [model.path.as_str()]);
    assert_eq!(setup.server.hits("/files/v2/model.gguf"), 1);
    assert_eq!(std::fs::read(setup.kit.join(&model.path)).unwrap(), blob);
    let lock = sync::read_lock(&setup.kit).unwrap();
    assert_eq!(lock.catalog.revision, "2026.12.07.1");
    assert_eq!((lock.kit_id, lock.created_at), (old.kit_id, old.created_at));
}

#[tokio::test]
async fn files_the_new_plan_drops_are_kept_with_their_reason() {
    let setup = Setup::new("update-kept").await;
    let old = filled_kit(
        &setup,
        &[
            (Slot::Chat, "qwen3.8-4b"),
            (Slot::Library, "wikipedia-en"),
            (Slot::Stt, "whisper-small"),
        ],
    )
    .await;

    let mut catalog = setup.catalog.clone();
    for entry in &mut catalog.entries {
        match entry.id.as_str() {
            "wikipedia-en" => entry.status = Status::Vanished,
            "whisper-small" => entry.status = Status::Deprecated,
            _ => {}
        }
    }
    catalog.entries.retain(|entry| entry.id != "whisper-cpp");
    publish(&setup, &mut catalog, "2026.12.07.1");
    let catalog = fetch(&setup).await;

    let diff = update::diff(&old, &catalog, false, 0);
    let mut reasons: Vec<(&str, KeptReason)> = diff
        .kept
        .iter()
        .map(|kept| (kept.file.entry.as_str(), kept.reason))
        .collect();
    reasons.dedup();
    assert_eq!(
        reasons,
        [
            ("wikipedia-en", KeptReason::Vanished),
            ("whisper-small", KeptReason::Deprecated),
            ("kiwix", KeptReason::NotPlanned),
            ("whisper-cpp", KeptReason::Gone),
        ]
    );
    assert!(diff.added.is_empty() && diff.changed.is_empty());
    assert_eq!(diff.lock.selection, old.selection);
    assert_eq!(diff.lock.storage, old.storage);

    let report = update_kit(&setup, &diff, &catalog).await;
    assert!(report.downloaded.is_empty());
    let lock = sync::read_lock(&setup.kit).unwrap();
    for kept in &diff.kept {
        let file = lock
            .files
            .iter()
            .find(|f| f.path == kept.file.path)
            .unwrap();
        assert_eq!(file.status, FileStatus::Kept);
        assert!(setup.kit.join(&file.path).is_file());
    }
}

#[tokio::test]
async fn kept_files_are_summed_up_per_entry() {
    let setup = Setup::new("update-kept-grouped").await;
    let mut lock = selecting(&setup, &[(Slot::Library, "wikipedia-en")]);
    // A second platform, so the runner has more than one build on the kit.
    lock.client.platforms = vec![Platform::MacosArm64, Platform::LinuxX64];
    let mut old = update::diff(&lock, &setup.catalog, false, 0).lock;
    for file in &mut old.files {
        file.status = FileStatus::Present;
    }
    let mut catalog = setup.catalog.clone();
    for entry in &mut catalog.entries {
        if entry.id == "wikipedia-en" {
            entry.status = Status::Vanished;
        }
    }

    let diff = update::diff(&old, &catalog, false, 0);

    let bytes_of = |id: &str| -> u64 {
        let files = old.files.iter().filter(|file| file.entry == id);
        files.map(|file| file.size).sum()
    };
    assert!(diff.kept.len() > 2, "{:?}", diff.kept);
    assert_eq!(
        diff.kept_by_entry(),
        [
            KeptEntry {
                entry: "wikipedia-en",
                reason: KeptReason::Vanished,
                bytes: bytes_of("wikipedia-en"),
            },
            KeptEntry {
                entry: "kiwix",
                reason: KeptReason::NotPlanned,
                bytes: bytes_of("kiwix"),
            },
        ]
    );
}

#[tokio::test]
async fn kept_files_still_take_their_space_in_the_new_plan() {
    let setup = Setup::new("update-kept-space").await;
    let mut alone = selecting(&setup, &[(Slot::Library, "wikipedia-en")]);
    let bytes = |lock: &Lock| -> u64 {
        let diff = update::diff(lock, &setup.catalog, false, 0);
        diff.lock.files.iter().map(|file| file.size).sum()
    };
    // One byte short of nopic, so Wikipedia steps down to mini.
    alone.storage = Storage {
        capacity_bytes: bytes(&alone) - 1,
        reserve_bytes: 0,
    };
    let wikipedia_bytes = bytes(&alone);
    assert!(wikipedia_bytes > 0);
    // A drive that holds Wikipedia but not the chat model next to it, even at mini.
    let mut lock = selecting(
        &setup,
        &[(Slot::Library, "wikipedia-en"), (Slot::Chat, "qwen3.8-4b")],
    );
    lock.storage = Storage {
        capacity_bytes: wikipedia_bytes + 1000,
        reserve_bytes: 0,
    };
    let mut old = update::diff(&lock, &setup.catalog, false, 0).lock;
    assert!(old.files.iter().all(|file| file.entry != "qwen3.8-4b"));
    for file in &mut old.files {
        file.status = FileStatus::Present;
    }
    let mut catalog = setup.catalog.clone();
    for entry in &mut catalog.entries {
        if entry.id == "wikipedia-en" {
            entry.status = Status::Vanished;
        }
    }

    // With nothing on the kit, the space Wikipedia used would go to the chat model.
    let mut empty = old.clone();
    for file in &mut empty.files {
        file.status = FileStatus::Pending;
    }
    let fresh = update::diff(&empty, &catalog, false, 0);
    assert!(fresh.added.iter().any(|file| file.entry == "qwen3.8-4b"));

    // On the kit, Wikipedia stays as kept and still fills the drive.
    let diff = update::diff(&old, &catalog, false, 0);
    assert!(
        diff.kept
            .iter()
            .any(|kept| kept.file.entry == "wikipedia-en")
    );
    assert!(diff.added.is_empty(), "{:?}", diff.added);
    assert_eq!(diff.lock.storage, lock.storage);
}

#[tokio::test]
async fn an_update_keeps_a_pinned_variant() {
    let setup = Setup::new("update-pin").await;
    let mut old = selecting(&setup, &[(Slot::Library, "wikipedia-en")]);
    old.selection[0].variant = Some("mini".into());

    let diff = update::diff(&old, &setup.catalog, false, 0);

    assert_eq!(diff.lock.selection, old.selection);
    let library: Vec<&str> = diff
        .lock
        .files
        .iter()
        .filter(|file| file.entry == "wikipedia-en")
        .map(|file| file.variant.as_str())
        .collect();
    assert_eq!(library, ["mini"]);
}
