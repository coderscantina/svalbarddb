//! A fixture server, its verified free catalog and a small planned lock.

#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use svalbard_core::sync::{self, Event, EventSink, Options};
use svalbard_fixtures::FixtureServer;
use svalbard_schema::{
    Catalog, CatalogRef, ClientInfo, FileStatus, Lock, LockedFile, Platform, Selection, Storage,
    Tier, Timestamp,
};

pub const BIG: &str = "library/wikipedia-en/nopic/wikipedia_en_all_nopic_2026-11.zim";
pub const SMALL: &str = "library/wikipedia-en/mini/wikipedia_en_all_mini_2026-11.zim";
pub const MODEL: &str = "models/chat/qwen3.8-4b/q4-k-m/qwen3.8-4b-q4_k_m.gguf";
pub const RUNNER: &str = "runners/macos-arm64/llama-cpp/b5123/llama-b5123-bin-macos-arm64.zip";

pub struct Setup {
    pub server: FixtureServer,
    pub catalog: Catalog,
    pub kit: PathBuf,
}

impl Setup {
    pub async fn new(name: &str) -> Self {
        let server = FixtureServer::start().unwrap();
        let client = reqwest::Client::new();
        let catalog = svalbard_core::catalog::fetch(&client, &server.catalog_url(Tier::Free))
            .await
            .unwrap()
            .catalog;
        let kit = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("kit-{name}"));
        let _ = std::fs::remove_dir_all(&kit);
        std::fs::create_dir_all(&kit).unwrap();
        Self {
            server,
            catalog,
            kit,
        }
    }

    /// A lock planning `paths`, all pending.
    pub fn plan(&self, paths: &[&str]) -> Lock {
        let files = self
            .catalog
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
            .collect::<Vec<_>>();
        assert_eq!(files.len(), paths.len(), "every path is in the catalog");
        let now = Timestamp::now();
        Lock {
            lock_version: 1,
            kit_id: "test-kit".into(),
            created_at: now,
            updated_at: now,
            catalog: CatalogRef {
                tier: Tier::Free,
                revision: self.catalog.revision.clone(),
            },
            storage: Storage {
                capacity_bytes: 1_000_000_000,
                reserve_bytes: 20_000_000,
            },
            profiles: vec![],
            languages: vec!["en".into()],
            selection: vec![Selection {
                slot: svalbard_schema::Slot::Chat,
                entry: "qwen3.8-4b".into(),
                variant: None,
            }],
            files,
            client: ClientInfo {
                version: "2026.12.0".into(),
                platforms: vec![Platform::MacosArm64],
            },
        }
    }

    /// The URL the catalog gives for a kit path.
    pub fn url(&self, path: &str) -> String {
        self.catalog
            .kit_files()
            .find(|file| file.path() == path)
            .unwrap()
            .file
            .url
            .clone()
    }

    pub async fn sync(&self, options: &Options) -> (sync::Report, Vec<Event>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: EventSink = {
            let events = Arc::clone(&events);
            Arc::new(move |event| {
                if !matches!(event, Event::Bytes(_)) {
                    events.lock().unwrap().push(event);
                }
            })
        };
        let report = sync::sync(&self.kit, &self.catalog, options, sink)
            .await
            .unwrap();
        let events = events.lock().unwrap().clone();
        (report, events)
    }
}

pub fn fast_retries(retries: u32) -> Options {
    Options {
        retries,
        retry_delay: Duration::ZERO,
        ..Options::default()
    }
}
