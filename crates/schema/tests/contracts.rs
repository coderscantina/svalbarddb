//! The contract examples in `docs/contracts/` deserialize into the schema types and serialize
//! back to the same document, so every contract field exists in the types and the reverse.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use svalbard_schema::{Catalog, Entitlement, Entry, HostProfile, Lock, ReleaseManifest};

fn assert_round_trip<T: Serialize + DeserializeOwned>(json: &str) {
    let original: Value = serde_json::from_str(json).expect("example is JSON");
    let typed: T = serde_json::from_value(original.clone()).expect("example fits the type");
    let back = serde_json::to_value(&typed).expect("type serializes");
    assert_eq!(back, original);
}

#[test]
fn catalog_example_round_trips() {
    assert_round_trip::<Catalog>(include_str!("data/catalog.json"));
}

#[test]
fn host_profile_example_round_trips() {
    assert_round_trip::<HostProfile>(include_str!("data/host-profile.json"));
}

#[test]
fn lock_example_round_trips() {
    assert_round_trip::<Lock>(include_str!("data/lock.json"));
}

#[test]
fn entitlement_example_round_trips() {
    assert_round_trip::<Entitlement>(include_str!("data/entitlement.json"));
}

#[test]
fn release_manifest_example_round_trips() {
    assert_round_trip::<ReleaseManifest>(include_str!("data/release.json"));
}

#[test]
fn source_entries_round_trip_through_json() {
    for source in [
        include_str!("data/entry.toml"),
        include_str!("data/runner.toml"),
    ] {
        let from_toml: Entry = toml::from_str(source).expect("source entry parses");
        let json = serde_json::to_string(&from_toml).expect("entry serializes to JSON");
        let from_json: Entry = serde_json::from_str(&json).expect("JSON entry parses");
        assert_eq!(from_json, from_toml);
        let toml_again = toml::to_string(&from_json).expect("entry serializes to TOML");
        let original: toml::Table = toml::from_str(source).expect("source is TOML");
        let again: toml::Table = toml::from_str(&toml_again).expect("output is TOML");
        assert_eq!(again, original);
    }
}

#[test]
fn variant_shape_must_match_slot() {
    let runner_as_chat =
        include_str!("data/runner.toml").replace(r#"slot = "runner""#, r#"slot = "chat""#);
    let error = toml::from_str::<Entry>(&runner_as_chat).expect_err("chat entry with platforms");
    assert!(
        error.to_string().contains("needs hardware variants"),
        "{error}"
    );

    let model_as_runner =
        include_str!("data/entry.toml").replace(r#"slot = "chat""#, r#"slot = "runner""#);
    let error =
        toml::from_str::<Entry>(&model_as_runner).expect_err("runner entry with min_ram_gb");
    assert!(
        error.to_string().contains("needs per-platform variants"),
        "{error}"
    );
}

#[test]
fn kit_files_follow_the_kit_layout() {
    let catalog: svalbard_schema::Catalog =
        serde_json::from_str(include_str!("data/catalog.json")).unwrap();
    let paths: Vec<String> = catalog.kit_files().map(|file| file.path()).collect();
    assert!(!paths.is_empty());
    for path in &paths {
        assert!(
            ["models/", "library/", "runners/", "tools/"]
                .iter()
                .any(|prefix| path.starts_with(prefix)),
            "{path}"
        );
    }
    assert_eq!(
        svalbard_schema::variant_dir(
            svalbard_schema::Slot::Runner,
            "llama-cpp",
            "b5123",
            Some(svalbard_schema::Platform::WindowsX64)
        ),
        "runners/windows-x64/llama-cpp/b5123"
    );
    assert_eq!(
        svalbard_schema::variant_dir(svalbard_schema::Slot::ChatUncensored, "x", "q4", None),
        "models/chat-uncensored/x/q4"
    );
}

/// Older builds must read catalogs, locks and tokens that gained optional fields later.
#[test]
fn unknown_fields_are_ignored() {
    fn with_extra(json: &str, pointer: &str) -> Value {
        let mut value: Value = serde_json::from_str(json).unwrap();
        value
            .pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .expect("pointer names an object")
            .insert("added_later".into(), Value::from(1));
        value
    }
    let catalog = include_str!("data/catalog.json");
    for pointer in ["", "/entries/0", "/entries/0/variants/0", "/profiles/0"] {
        serde_json::from_value::<Catalog>(with_extra(catalog, pointer)).expect(pointer);
    }
    let lock = include_str!("data/lock.json");
    for pointer in ["", "/selection/0", "/files/0", "/profiles/0", "/client"] {
        serde_json::from_value::<Lock>(with_extra(lock, pointer)).expect(pointer);
    }
    serde_json::from_value::<Entitlement>(with_extra(include_str!("data/entitlement.json"), ""))
        .unwrap();
}
