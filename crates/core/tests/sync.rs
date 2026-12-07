//! Sync against the local fixture server: full runs, resume, bad bytes and missing files.

mod common;

use common::{BIG, MODEL, RUNNER, SMALL, Setup, fast_retries};
use svalbard_core::sync::{self, Event, FileError, Options, PARTIAL_DIR};
use svalbard_fixtures::Fault;
use svalbard_schema::{FileStatus, Platform};

fn status(setup: &Setup, path: &str) -> FileStatus {
    let lock = sync::read_lock(&setup.kit).unwrap();
    lock.files
        .iter()
        .find(|file| file.path == path)
        .unwrap()
        .status
}

#[tokio::test]
async fn syncs_a_planned_kit_that_then_verifies() {
    let setup = Setup::new("full").await;
    sync::apply_plan(&setup.kit, setup.plan(&[BIG, SMALL, MODEL, RUNNER])).unwrap();
    let client_binary = setup.kit.join("fake-svalbard");
    std::fs::write(&client_binary, b"binary").unwrap();
    let options = Options {
        client_binary: Some(client_binary.clone()),
        ..Options::default()
    };

    let (report, _) = setup.sync(&options).await;
    std::fs::remove_file(&client_binary).unwrap();

    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.downloaded.len(), 4);
    let lock = sync::read_lock(&setup.kit).unwrap();
    assert!(
        lock.files
            .iter()
            .all(|file| file.status == FileStatus::Present)
    );
    assert!(setup.kit.join("LICENSES/llama-cpp.txt").is_file());
    assert!(setup.kit.join("LICENSES/wikipedia-en.txt").is_file());
    let readme = std::fs::read_to_string(setup.kit.join("README.txt")).unwrap();
    assert!(readme.contains("Qwen 3.8 4B"), "{readme}");
    let on_this_platform =
        svalbard_core::host::platform(std::env::consts::OS, std::env::consts::ARCH)
            == Some(Platform::MacosArm64);
    assert_eq!(report.missing_binaries.is_empty(), on_this_platform);
    assert_eq!(
        std::fs::read_dir(setup.kit.join(PARTIAL_DIR))
            .unwrap()
            .count(),
        0
    );

    let verified = svalbard_core::verify::verify(&setup.kit, |_, _| {}).unwrap();
    assert!(verified.is_valid());
    assert_eq!(verified.ok, 4);
    assert!(verified.extra.is_empty(), "{:?}", verified.extra);

    // A second run finds nothing to do.
    let (again, _) = setup.sync(&Options::default()).await;
    assert!(again.downloaded.is_empty() && again.failed.is_empty());
}

#[tokio::test]
async fn resumes_a_cut_download_from_its_partial_file() {
    let setup = Setup::new("resume").await;
    sync::apply_plan(&setup.kit, setup.plan(&[BIG])).unwrap();
    setup.server.inject(
        &setup.url(BIG),
        Fault::Truncate {
            after_bytes: 100_000,
        },
    );

    let (report, _) = setup.sync(&fast_retries(0)).await;
    assert!(
        matches!(report.failed[..], [(_, FileError::Network(_))]),
        "{:?}",
        report.failed
    );
    let partials: Vec<_> = std::fs::read_dir(setup.kit.join(PARTIAL_DIR))
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .collect();
    assert_eq!(partials, [100_000]);
    assert_eq!(status(&setup, BIG), FileStatus::Pending);

    setup.server.clear(&setup.url(BIG));
    let (report, events) = setup.sync(&fast_retries(0)).await;
    assert_eq!(report.downloaded, [BIG]);
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Start {
            resume_from: 100_000,
            ..
        }
    )));
    assert_eq!(status(&setup, BIG), FileStatus::Present);
    assert!(
        svalbard_core::verify::verify(&setup.kit, |_, _| {})
            .unwrap()
            .is_valid()
    );
}

#[tokio::test]
async fn corrupt_bytes_are_retried_and_never_replace_a_good_file() {
    let setup = Setup::new("corrupt").await;
    sync::apply_plan(&setup.kit, setup.plan(&[SMALL, MODEL])).unwrap();
    // An older, good copy already sits where the new file goes.
    let dest = setup.kit.join(SMALL);
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    std::fs::write(&dest, b"previous version").unwrap();
    setup.server.inject(&setup.url(SMALL), Fault::Corrupt);

    let (report, events) = setup.sync(&fast_retries(2)).await;

    assert!(
        matches!(report.failed[..], [(_, FileError::Hash { .. })]),
        "{:?}",
        report.failed
    );
    assert_eq!(setup.server.hits(&setup.url(SMALL)), 3);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, Event::Retry { .. }))
            .count(),
        2
    );
    assert_eq!(std::fs::read(&dest).unwrap(), b"previous version");
    assert_eq!(status(&setup, SMALL), FileStatus::Pending);
    assert_eq!(status(&setup, MODEL), FileStatus::Present);
}

#[tokio::test]
async fn a_missing_file_fails_alone_and_leaves_a_valid_kit() {
    let setup = Setup::new("not-found").await;
    sync::apply_plan(&setup.kit, setup.plan(&[SMALL, MODEL, RUNNER])).unwrap();
    setup.server.inject(&setup.url(MODEL), Fault::NotFound);

    let (report, _) = setup.sync(&fast_retries(3)).await;

    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, MODEL);
    assert_eq!(
        setup.server.hits(&setup.url(MODEL)),
        1,
        "a 404 is not retried"
    );
    assert_eq!(report.downloaded.len(), 2);
    let verified = svalbard_core::verify::verify(&setup.kit, |_, _| {}).unwrap();
    assert!(verified.is_valid());
    assert_eq!(verified.ok, 2);
    assert_eq!(verified.pending, [MODEL]);
}

#[tokio::test]
async fn a_new_plan_keeps_dropped_files_as_kept() {
    let setup = Setup::new("replan").await;
    sync::apply_plan(&setup.kit, setup.plan(&[SMALL, MODEL])).unwrap();
    setup.sync(&Options::default()).await;
    let first = sync::read_lock(&setup.kit).unwrap();

    let mut plan = setup.plan(&[MODEL, RUNNER]);
    plan.kit_id = "another-id".into();
    let lock = sync::apply_plan(&setup.kit, plan).unwrap();

    assert_eq!(lock.kit_id, first.kit_id);
    assert_eq!(lock.created_at, first.created_at);
    let statuses: Vec<(&str, FileStatus)> = lock
        .files
        .iter()
        .map(|file| (file.path.as_str(), file.status))
        .collect();
    assert_eq!(
        statuses,
        [
            (MODEL, FileStatus::Present),
            (RUNNER, FileStatus::Pending),
            (SMALL, FileStatus::Kept),
        ]
    );
}

#[tokio::test]
async fn refuses_a_plan_for_another_catalog_revision() {
    let setup = Setup::new("revision").await;
    let mut plan = setup.plan(&[SMALL]);
    plan.catalog.revision = "2020.01.01.1".into();
    sync::apply_plan(&setup.kit, plan).unwrap();
    let error = sync::sync(
        &setup.kit,
        &setup.catalog,
        &Options::default(),
        std::sync::Arc::new(|_| {}),
    )
    .await
    .unwrap_err();
    assert!(matches!(error, sync::SyncError::Revision { .. }), "{error}");
}

#[tokio::test]
async fn a_file_on_two_paths_downloads_once() {
    let mut setup = Setup::new("shared").await;
    // Give the mini variant the nopic file's bytes under its own path.
    let entry = setup
        .catalog
        .entries
        .iter_mut()
        .find(|entry| entry.id == "wikipedia-en")
        .unwrap();
    let svalbard_schema::Variants::Hardware(variants) = &mut entry.variants else {
        panic!("wikipedia-en has hardware variants");
    };
    let nopic = variants.iter().find(|v| v.id == "nopic").unwrap().files[0].clone();
    let mini = &mut variants.iter_mut().find(|v| v.id == "mini").unwrap().files[0];
    (mini.url, mini.size, mini.sha256) = (nopic.url.clone(), nopic.size, nopic.sha256.clone());
    sync::apply_plan(&setup.kit, setup.plan(&[BIG, SMALL])).unwrap();

    let (report, _) = setup.sync(&Options::default()).await;

    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.downloaded.len(), 2);
    assert_eq!(setup.server.hits(&nopic.url), 1);
    assert_eq!(
        std::fs::read(setup.kit.join(SMALL)).unwrap(),
        std::fs::read(setup.kit.join(BIG)).unwrap()
    );
    assert_eq!(status(&setup, SMALL), FileStatus::Present);
}
