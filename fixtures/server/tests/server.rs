use std::time::{Duration, Instant};

use reqwest::StatusCode;
use reqwest::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use sha2::{Digest, Sha256};
use svalbard_fixtures::{Fault, FixtureServer, fixtures_dir, test_key_ring};
use svalbard_schema::{Tier, Variants, verify_catalog};

const BIG: &str = "/files/library/wikipedia-en/nopic/wikipedia_en_all_nopic_2026-11.zim";
const SMALL: &str = "/files/library/wikipedia-en/mini/wikipedia_en_all_mini_2026-11.zim";

fn file_bytes(path: &str) -> Vec<u8> {
    std::fs::read(fixtures_dir().join(&path[1..])).unwrap()
}

async fn get(server: &FixtureServer, path: &str, range: Option<&str>) -> reqwest::Response {
    let mut request = reqwest::Client::new().get(format!("{}{path}", server.base_url()));
    if let Some(range) = range {
        request = request.header(RANGE, range);
    }
    request.send().await.unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[tokio::test]
async fn serves_full_files_and_single_ranges() {
    let server = FixtureServer::start().unwrap();
    let full = file_bytes(BIG);
    let len = full.len();
    assert_eq!(len, 256 * 1024);

    let response = get(&server, BIG, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[ACCEPT_RANGES], "bytes");
    assert_eq!(response.bytes().await.unwrap(), full);

    for (range, slice, content_range) in [
        ("bytes=100-199", 100..200, format!("bytes 100-199/{len}")),
        (
            "bytes=1000-",
            1000..len,
            format!("bytes 1000-{}/{len}", len - 1),
        ),
        (
            "bytes=-500",
            len - 500..len,
            format!("bytes {}-{}/{len}", len - 500, len - 1),
        ),
    ] {
        let response = get(&server, BIG, Some(range)).await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT, "{range}");
        assert_eq!(response.headers()[CONTENT_RANGE], content_range.as_str());
        assert_eq!(response.headers()[ACCEPT_RANGES], "bytes");
        assert_eq!(response.bytes().await.unwrap(), full[slice]);
    }

    let response = get(&server, BIG, Some(&format!("bytes={len}-"))).await;
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        response.headers()[CONTENT_RANGE],
        format!("bytes */{len}").as_str()
    );

    let response = get(&server, BIG, Some("bytes=0-9,20-29")).await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "multi-range gets the full body"
    );
    assert_eq!(response.bytes().await.unwrap().len(), len);

    assert_eq!(
        get(&server, "/files/nope.bin", None).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.hits(BIG), 6);
}

#[tokio::test]
async fn rewritten_catalog_verifies_and_points_at_the_server() {
    let server = FixtureServer::start().unwrap();
    let url = server.catalog_url(Tier::Pro);
    let client = reqwest::Client::new();
    let json = client
        .get(&url)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let signature = client
        .get(format!("{url}.sig"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let catalog = verify_catalog(&json, &signature, &test_key_ring().unwrap()).unwrap();

    let entry = catalog
        .entries
        .iter()
        .find(|e| e.id == "qwen3.8-4b")
        .unwrap();
    let Variants::Hardware(variants) = &entry.variants else {
        panic!("chat entries have hardware variants");
    };
    let file = &variants[0].files[0];
    assert!(
        file.url
            .starts_with(&format!("{}/files/", server.base_url()))
    );
    let body = client
        .get(&file.url)
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(sha256(&body), file.sha256);
}

#[tokio::test]
async fn injects_and_clears_faults() {
    let server = FixtureServer::start().unwrap();
    let full = file_bytes(BIG);

    server.inject(BIG, Fault::NotFound);
    assert_eq!(
        get(&server, BIG, None).await.status(),
        StatusCode::NOT_FOUND
    );

    server.inject(BIG, Fault::ServerError);
    assert_eq!(
        get(&server, BIG, None).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );

    server.inject(BIG, Fault::Corrupt);
    let body = get(&server, BIG, None).await.bytes().await.unwrap();
    assert_eq!(body.len(), full.len());
    assert_eq!(body.iter().zip(&full).filter(|(a, b)| a != b).count(), 1);
    assert_ne!(sha256(&body), sha256(&full));

    server.inject(BIG, Fault::Truncate { after_bytes: 1000 });
    let response = get(&server, BIG, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[CONTENT_LENGTH],
        full.len().to_string().as_str()
    );
    assert!(response.bytes().await.is_err(), "the body ends early");

    server.clear(BIG);
    assert_eq!(get(&server, BIG, None).await.bytes().await.unwrap(), full);

    // A full URL works as the path, and faults apply to catalogs too.
    let catalog = server.catalog_url(Tier::Free);
    server.inject(&catalog, Fault::NotFound);
    assert_eq!(
        get(&server, "/catalog-free.json", None).await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(server.hits(&catalog), 1);
}

#[tokio::test]
async fn slow_fault_paces_the_body() {
    let server = FixtureServer::start().unwrap();
    let full = file_bytes(SMALL);
    // 4096 bytes in 1024-byte chunks, one every 100 ms.
    server.inject(
        SMALL,
        Fault::Slow {
            bytes_per_sec: 10 * 1024,
        },
    );
    let started = Instant::now();
    let body = get(&server, SMALL, None).await.bytes().await.unwrap();
    assert!(started.elapsed() >= Duration::from_millis(350));
    assert_eq!(body, full);
}

#[tokio::test]
async fn control_endpoint_sets_and_clears_faults() {
    let server = FixtureServer::start().unwrap();
    let client = reqwest::Client::new();
    let control = format!("{}/_fault", server.base_url());
    let set = format!(r#"{{"path": "{SMALL}", "fault": {{"kind": "server_error"}}}}"#);
    let response = client.post(&control).body(set).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        get(&server, SMALL, None).await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );

    let clear = format!(r#"{{"path": "{SMALL}", "fault": null}}"#);
    client.post(&control).body(clear).send().await.unwrap();
    assert_eq!(get(&server, SMALL, None).await.status(), StatusCode::OK);

    let response = client.post(&control).body("{").send().await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
