//! Download throughput through the full sync path: HTTP, streaming sha256, disk writes and
//! the lock. Ignored by default because it writes 1 GiB. Run it in release mode:
//!
//! ```sh
//! cargo test -p svalbard-core --release --test throughput -- --ignored --nocapture
//! ```

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use svalbard_core::sync::{self, Options};
use svalbard_schema::{Catalog, FileStatus, Lock, Variants};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const SIZE: u64 = 1 << 30;
const BLOCK: usize = 1 << 20;
/// 1 Gbit/s.
const LINK: u64 = 125_000_000;
const PATH: &str = "library/wikipedia-en/nopic/wikipedia_en_all_nopic_2026-11.zim";

fn block() -> Vec<u8> {
    (0..BLOCK).map(|i| (i % 251) as u8).collect()
}

/// Serves `SIZE` bytes of the repeated block at any path, honoring `Range: bytes=N-`, at
/// most `rate` bytes per second when given.
async fn serve(rate: Option<u64>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/big", listener.local_addr().unwrap());
    let block = Arc::new(block());
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let block = Arc::clone(&block);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0; 1024];
                while !request.ends_with(b"\r\n\r\n") {
                    let read = socket.read(&mut buffer).await.unwrap();
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&buffer[..read]);
                }
                let request = String::from_utf8_lossy(&request).to_lowercase();
                let start: u64 = request
                    .lines()
                    .find_map(|line| line.strip_prefix("range: bytes="))
                    .and_then(|range| range.trim_end_matches('-').parse().ok())
                    .unwrap_or(0);
                let head = if start > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{}/{SIZE}\r\n\r\n",
                        SIZE - start,
                        SIZE - 1
                    )
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {SIZE}\r\n\r\n")
                };
                socket.write_all(head.as_bytes()).await.unwrap();
                let started = Instant::now();
                let mut sent = start;
                while sent < SIZE {
                    let offset = (sent % BLOCK as u64) as usize;
                    let len = (BLOCK - offset).min((SIZE - sent) as usize);
                    if socket
                        .write_all(&block[offset..offset + len])
                        .await
                        .is_err()
                    {
                        return;
                    }
                    sent += len as u64;
                    if let Some(rate) = rate {
                        let due = Duration::from_secs_f64((sent - start) as f64 / rate as f64);
                        if let Some(wait) = due.checked_sub(started.elapsed()) {
                            tokio::time::sleep(wait).await;
                        }
                    }
                }
            });
        }
    });
    url
}

/// The fixture catalog with the big ZIM pointing at `url` and sized to `SIZE`.
fn catalog(url: &str, sha256: &str) -> Catalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog/dist/catalog-free.json");
    let mut catalog: Catalog = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let entry = catalog
        .entries
        .iter_mut()
        .find(|entry| entry.id == "wikipedia-en")
        .unwrap();
    let Variants::Hardware(variants) = &mut entry.variants else {
        unreachable!()
    };
    let file = &mut variants.iter_mut().find(|v| v.id == "nopic").unwrap().files[0];
    file.url = url.to_owned();
    file.size = SIZE;
    file.sha256 = sha256.to_owned();
    catalog
}

fn lock(catalog: &Catalog) -> Lock {
    let mut lock: Lock =
        serde_json::from_str(include_str!("../../schema/tests/data/lock.json")).unwrap();
    lock.catalog.tier = catalog.tier;
    lock.catalog.revision = catalog.revision.clone();
    let file = catalog
        .kit_files()
        .find(|file| file.path() == PATH)
        .unwrap();
    lock.files = vec![svalbard_schema::LockedFile {
        path: PATH.to_owned(),
        entry: file.entry.id.clone(),
        variant: file.variant.to_owned(),
        size: SIZE,
        sha256: file.file.sha256.clone(),
        status: FileStatus::Pending,
    }];
    lock.client.platforms = vec![];
    lock
}

async fn measure(rate: Option<u64>, sha256: &str) -> f64 {
    let url = serve(rate).await;
    let catalog = catalog(&url, sha256);
    let kit = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kit-throughput");
    let _ = std::fs::remove_dir_all(&kit);
    std::fs::create_dir_all(&kit).unwrap();
    sync::apply_plan(&kit, lock(&catalog)).unwrap();

    let started = Instant::now();
    let report = sync::sync(&kit, &catalog, &Options::default(), Arc::new(|_| {}))
        .await
        .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(report.downloaded, [PATH], "{:?}", report.failed);
    std::fs::remove_dir_all(&kit).unwrap();
    SIZE as f64 / elapsed.as_secs_f64()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "writes 1 GiB; run in release mode for the evidence report"]
async fn saturates_a_gigabit_link() {
    let block = block();
    let mut hasher = Sha256::new();
    for _ in 0..SIZE / BLOCK as u64 {
        hasher.update(&block);
    }
    let sha256: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    let unthrottled = measure(None, &sha256).await;
    let throttled = measure(Some(LINK), &sha256).await;
    println!("unthrottled: {:.0} MB/s", unthrottled / 1e6);
    println!(
        "throttled to 1 Gbit/s: {:.1} MB/s, {:.1}% of the link",
        throttled / 1e6,
        throttled / LINK as f64 * 100.0
    );
    assert!(throttled >= LINK as f64 * 0.95, "{throttled}");
}
