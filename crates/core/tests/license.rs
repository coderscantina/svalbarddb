//! Activation, deactivation and offline verification against the fixture licensing API.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use svalbard_core::license::{self, Access, ActiveDevices, Api, Error, Freed};
use svalbard_fixtures::{
    DEVICE_LIMIT, FixtureServer, REVOKED_TEST_KEY, TEST_KEY_ID, VALID_TEST_KEY, fixtures_dir,
    test_key_ring, test_signing_key,
};
use svalbard_schema::{
    Catalog, Entitlement, KeyRing, LicenseKey, Plan, Tier, Timestamp, TokenFile, sign_entitlement,
};

/// A directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "svalbard-license-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn key(text: &str) -> LicenseKey {
    LicenseKey::parse(text).unwrap()
}

fn ring() -> KeyRing {
    test_key_ring().unwrap()
}

fn fixture_catalog() -> Catalog {
    let dist = fixtures_dir().join("catalog/dist");
    let json = std::fs::read(dist.join("catalog-free.json")).unwrap();
    let sig = std::fs::read_to_string(dist.join("catalog-free.json.sig")).unwrap();
    svalbard_schema::verify_catalog(&json, &sig, &ring()).unwrap()
}

fn activate(api: &Api, config: &Path, label: &str) -> Result<Entitlement, Error> {
    license::activate(
        api,
        config,
        None,
        &key(VALID_TEST_KEY),
        label,
        &ring(),
        Timestamp::now(),
    )
}

#[test]
fn activation_stores_a_token_that_verifies_offline() {
    let server = FixtureServer::start().unwrap();
    let api = Api::new(&server.api_url()).unwrap();
    let (config, kit) = (TempDir::new(), TempDir::new());

    let entitlement = license::activate(
        &api,
        config.path(),
        Some(kit.path()),
        &key(VALID_TEST_KEY),
        "Home Mac",
        &ring(),
        Timestamp::now(),
    )
    .unwrap();
    assert_eq!(entitlement.license_hash, key(VALID_TEST_KEY).hash());
    assert_eq!(entitlement.device_label, "Home Mac");
    assert_eq!(entitlement.key_id, TEST_KEY_ID);
    drop(server);

    // The server is gone: verification needs only the files and the key ring.
    let now = Timestamp::now();
    let access = license::access(config.path(), None, &ring(), Some(&fixture_catalog()), now);
    assert_eq!(access.unwrap(), Access::Pro(entitlement.clone()));
    let kit_only = license::access(
        &config.path().join("other"),
        Some(kit.path()),
        &ring(),
        None,
        now,
    );
    assert_eq!(kit_only.unwrap(), Access::Pro(entitlement));
}

#[test]
fn a_token_with_one_changed_byte_fails() {
    let server = FixtureServer::start().unwrap();
    let api = Api::new(&server.api_url()).unwrap();
    let (config, kit) = (TempDir::new(), TempDir::new());
    license::activate(
        &api,
        config.path(),
        Some(kit.path()),
        &key(VALID_TEST_KEY),
        "Home Mac",
        &ring(),
        Timestamp::now(),
    )
    .unwrap();

    let path = license::kit_token_path(kit.path());
    let mut token: TokenFile = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut payload = base64_decode(&token.payload);
    let label = payload.windows(8).position(|w| w == b"Home Mac").unwrap();
    payload[label] = b'h';
    token.payload = base64_encode(&payload);
    std::fs::write(&path, serde_json::to_vec(&token).unwrap()).unwrap();

    let result = license::load_entitlement(&path, &ring(), Timestamp::now());
    assert!(matches!(
        result,
        Err(Error::Token(svalbard_schema::Error::BadSignature))
    ));
}

#[test]
fn a_sixth_device_is_refused_until_one_deactivates() {
    let server = FixtureServer::start().unwrap();
    let api = Api::new(&server.api_url()).unwrap();
    let configs: Vec<TempDir> = (0..=DEVICE_LIMIT).map(|_| TempDir::new()).collect();
    for (n, config) in configs.iter().take(DEVICE_LIMIT).enumerate() {
        activate(&api, config.path(), &format!("Device {n}")).unwrap();
    }
    // Activating an active device again takes no extra slot.
    activate(&api, configs[0].path(), "Device 0").unwrap();

    let sixth = configs[DEVICE_LIMIT].path();
    match activate(&api, sixth, "Device 5") {
        Err(Error::DeviceLimit {
            devices: ActiveDevices::Listed(devices),
        }) => {
            let labels: Vec<&str> = devices.iter().map(|device| device.label.as_str()).collect();
            assert_eq!(
                labels,
                ["Device 0", "Device 1", "Device 2", "Device 3", "Device 4"]
            );
            let first = license::load_entitlement(
                &configs[0].path().join("entitlement.json"),
                &ring(),
                Timestamp::now(),
            );
            assert_eq!(devices[0].device_id, first.unwrap().unwrap().device_id);
        }
        other => panic!("expected the device limit, got {other:?}"),
    }
    let now = Timestamp::now();
    assert_eq!(
        license::access(sixth, None, &ring(), None, now).unwrap(),
        Access::Free
    );

    license::deactivate(&api, configs[2].path(), None, None, None).unwrap();
    assert_eq!(
        license::access(configs[2].path(), None, &ring(), None, now).unwrap(),
        Access::Free
    );
    activate(&api, sixth, "Device 5").unwrap();
}

#[test]
fn a_lost_device_is_freed_by_its_id() {
    let server = FixtureServer::start().unwrap();
    let api = Api::new(&server.api_url()).unwrap();
    let configs: Vec<TempDir> = (0..=DEVICE_LIMIT).map(|_| TempDir::new()).collect();
    let lost = activate(&api, configs[0].path(), "Lost").unwrap();
    for config in &configs[1..DEVICE_LIMIT] {
        activate(&api, config.path(), "Kept").unwrap();
    }
    let new = configs[DEVICE_LIMIT].path();
    assert!(activate(&api, new, "New").is_err());

    let freed = license::deactivate(
        &api,
        new,
        None,
        Some(&key(VALID_TEST_KEY)),
        Some(&lost.device_id),
    );
    assert_eq!(freed.unwrap(), Freed::OtherDevice);
    activate(&api, new, "New").unwrap();

    // Freeing another device keeps this one's entitlement.
    let freed = license::deactivate(&api, new, None, None, Some(&lost.device_id));
    assert_eq!(freed.unwrap(), Freed::OtherDevice);
    let access = license::access(new, None, &ring(), None, Timestamp::now()).unwrap();
    assert!(matches!(access, Access::Pro(_)));
}

#[test]
fn a_device_limit_with_labels_only_still_reads() {
    // The fixture server serves files by GET only, so a one-shot listener answers the POST.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        // The JSON body ends the request.
        while !request.ends_with(b"}") {
            let read = stream.read(&mut buffer).unwrap();
            assert!(read > 0, "the request ended early");
            request.extend_from_slice(&buffer[..read]);
        }
        let body = r#"{"error":"device_limit","message":"full","active_devices":["Mac","PC"]}"#;
        write!(
            stream,
            "HTTP/1.1 409 Conflict\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });

    let config = TempDir::new();
    match activate(&Api::new(&url).unwrap(), config.path(), "New") {
        Err(Error::DeviceLimit { devices }) => assert_eq!(
            devices,
            ActiveDevices::Labels(vec!["Mac".to_owned(), "PC".to_owned()])
        ),
        other => panic!("expected the device limit, got {other:?}"),
    }
    server.join().unwrap();
}

#[test]
fn deactivation_removes_the_kit_token_only_when_it_is_this_devices() {
    let server = FixtureServer::start().unwrap();
    let api = Api::new(&server.api_url()).unwrap();
    let (mine, other, kit) = (TempDir::new(), TempDir::new(), TempDir::new());
    let valid = key(VALID_TEST_KEY);
    let now = Timestamp::now();
    license::activate(
        &api,
        mine.path(),
        Some(kit.path()),
        &valid,
        "Mine",
        &ring(),
        now,
    )
    .unwrap();
    license::activate(&api, other.path(), None, &valid, "Other", &ring(), now).unwrap();

    license::deactivate(&api, other.path(), Some(kit.path()), None, None).unwrap();
    assert!(license::kit_token_path(kit.path()).exists());

    license::deactivate(&api, mine.path(), Some(kit.path()), None, None).unwrap();
    assert!(!license::kit_token_path(kit.path()).exists());
    assert!(matches!(
        license::deactivate(&api, mine.path(), None, None, None),
        Err(Error::NotActivated)
    ));
}

#[test]
fn the_api_refuses_revoked_and_unknown_keys() {
    let server = FixtureServer::start().unwrap();
    let api = Api::new(&server.api_url()).unwrap();
    let config = TempDir::new();
    let unknown = LicenseKey::generate(&mut rand::rng());
    for (key, status, code) in [
        (key(REVOKED_TEST_KEY), 403, "license_revoked"),
        (unknown, 404, "unknown_key"),
    ] {
        let result = license::activate(
            &api,
            config.path(),
            None,
            &key,
            "Mac",
            &ring(),
            Timestamp::now(),
        );
        match result {
            Err(Error::Api {
                status: s, code: c, ..
            }) => assert_eq!((s, c.as_str()), (status, code)),
            other => panic!("expected {code}, got {other:?}"),
        }
    }
}

#[test]
fn a_token_from_an_untrusted_key_is_not_stored() {
    let server = FixtureServer::start().unwrap();
    let api = Api::new(&server.api_url()).unwrap();
    let config = TempDir::new();
    let result = license::activate(
        &api,
        config.path(),
        None,
        &key(VALID_TEST_KEY),
        "Mac",
        &KeyRing::new(),
        Timestamp::now(),
    );
    assert!(matches!(
        result,
        Err(Error::Token(svalbard_schema::Error::BadSignature))
    ));
    assert_eq!(
        license::access(config.path(), None, &ring(), None, Timestamp::now()).unwrap(),
        Access::Free
    );
}

#[test]
fn a_revoked_license_drops_pro_access() {
    // A token issued before the refund, carried on the kit.
    let kit = TempDir::new();
    let entitlement = Entitlement {
        v: 1,
        license_hash: key(REVOKED_TEST_KEY).hash(),
        tier: Tier::Pro,
        plan: Plan::Lifetime,
        device_id: "6f9619ff-8b86-4011-b42d-00c04fc964ff".to_owned(),
        device_label: "Home Mac".to_owned(),
        issued_at: "2026-12-01T12:00:00Z".parse().unwrap(),
        expires_at: None,
        key_id: TEST_KEY_ID.to_owned(),
    };
    let token = sign_entitlement(&entitlement, &test_signing_key().unwrap()).unwrap();
    let path = license::kit_token_path(kit.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, serde_json::to_vec(&token).unwrap()).unwrap();

    let config = TempDir::new();
    let now = Timestamp::now();
    let catalog = fixture_catalog();
    assert_eq!(
        license::access(config.path(), Some(kit.path()), &ring(), None, now).unwrap(),
        Access::Pro(entitlement.clone())
    );
    assert_eq!(
        license::access(
            config.path(),
            Some(kit.path()),
            &ring(),
            Some(&catalog),
            now
        )
        .unwrap(),
        Access::Revoked(entitlement)
    );
}

fn base64_decode(text: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap()
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
