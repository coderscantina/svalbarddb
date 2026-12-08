//! Offline verification of a synced kit.

mod common;

use common::{MODEL, SMALL, Setup};
use svalbard_core::sync::{self, Options};
use svalbard_core::verify::{Corruption, mark_for_repair, verify};

#[tokio::test]
async fn reports_missing_corrupt_and_extra_files() {
    let setup = Setup::new("verify").await;
    sync::apply_plan(&setup.kit, setup.plan(&[SMALL, MODEL])).unwrap();
    setup.sync(&Options::default()).await;
    // Stop the server: verify never needs it.
    let kit = setup.kit.clone();
    drop(setup);

    let model = kit.join(MODEL);
    let mut bytes = std::fs::read(&model).unwrap();
    bytes[10] ^= 0xff;
    std::fs::write(&model, bytes).unwrap();
    std::fs::remove_file(kit.join(SMALL)).unwrap();
    std::fs::write(kit.join("models/notes.txt"), b"mine").unwrap();
    std::fs::write(kit.join(".DS_Store"), b"").unwrap();

    let mut seen = 0;
    let report = verify(&kit, |_, _| seen += 1).unwrap();

    assert_eq!(seen, 2);
    assert!(!report.is_valid());
    assert_eq!(report.missing, [SMALL]);
    assert!(matches!(report.corrupt[..], [(ref path, Corruption::Hash { .. })] if path == MODEL));
    assert_eq!(report.extra, ["models/notes.txt"]);
}

#[tokio::test]
async fn sync_repairs_the_files_verify_marks() {
    let setup = Setup::new("verify-repair").await;
    sync::apply_plan(&setup.kit, setup.plan(&[SMALL, MODEL])).unwrap();
    setup.sync(&Options::default()).await;

    let model = setup.kit.join(MODEL);
    let mut bytes = std::fs::read(&model).unwrap();
    bytes[10] ^= 0xff;
    std::fs::write(&model, bytes).unwrap();
    std::fs::remove_file(setup.kit.join(SMALL)).unwrap();

    let report = verify(&setup.kit, |_, _| {}).unwrap();
    assert_eq!(mark_for_repair(&setup.kit, &report).unwrap(), 2);
    let (repaired, _) = setup.sync(&Options::default()).await;

    assert_eq!(repaired.downloaded.len(), 2, "{repaired:?}");
    assert!(verify(&setup.kit, |_, _| {}).unwrap().is_valid());
}
