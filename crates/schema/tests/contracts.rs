//! The contract examples in `docs/contracts/` deserialize into the schema types and serialize
//! back to the same document, so every contract field exists in the types and the reverse.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use svalbard_schema::{Catalog, Entitlement, Entry, HostProfile, Lock};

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
