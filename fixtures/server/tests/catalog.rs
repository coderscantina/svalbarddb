use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use svalbard_fixtures::{
    REVOKED_TEST_KEY, VALID_TEST_KEY, build, diff, fixtures_dir, test_key_ring,
};
use svalbard_schema::{
    Catalog, CatalogSource, Entry, LicenseKey, Slot, Status, Tier, Variants, to_canonical_json,
    verify_catalog,
};

fn entry_sources() -> Vec<PathBuf> {
    let catalog = fixtures_dir().join("catalog");
    let mut paths: Vec<PathBuf> = fs::read_dir(&catalog)
        .unwrap()
        .map(|dir| dir.unwrap().path())
        .filter(|dir| dir.is_dir() && !dir.ends_with("dist"))
        .flat_map(|dir| fs::read_dir(dir).unwrap().map(|file| file.unwrap().path()))
        .collect();
    paths.sort();
    paths
}

fn dist(name: &str) -> Vec<u8> {
    fs::read(fixtures_dir().join("catalog/dist").join(name)).unwrap()
}

fn compiled(tier: Tier) -> Catalog {
    let name = match tier {
        Tier::Free => "catalog-free.json",
        Tier::Pro => "catalog-pro.json",
    };
    let signature = String::from_utf8(dist(&format!("{name}.sig"))).unwrap();
    verify_catalog(&dist(name), &signature, &test_key_ring().unwrap()).unwrap()
}

#[test]
fn entry_sources_round_trip_through_json() {
    let paths = entry_sources();
    assert!(paths.len() > 10);
    for path in paths {
        let text = fs::read_to_string(&path).unwrap();
        let entry: Entry = toml::from_str(&text).unwrap();
        assert_eq!(toml::to_string(&entry).unwrap(), text, "{}", path.display());
        let json = serde_json::to_vec(&entry).unwrap();
        assert_eq!(serde_json::from_slice::<Entry>(&json).unwrap(), entry);
    }

    let text = fs::read_to_string(fixtures_dir().join("catalog/catalog.toml")).unwrap();
    let source: CatalogSource = toml::from_str(&text).unwrap();
    let again: CatalogSource = toml::from_str(&toml::to_string(&source).unwrap()).unwrap();
    assert_eq!(again, source);
}

#[test]
fn compiled_catalogs_match_sources_and_reserialize_to_the_signed_bytes() {
    let source: CatalogSource =
        toml::from_str(&fs::read_to_string(fixtures_dir().join("catalog/catalog.toml")).unwrap())
            .unwrap();
    let entries: Vec<Entry> = entry_sources()
        .iter()
        .map(|path| toml::from_str(&fs::read_to_string(path).unwrap()).unwrap())
        .collect();
    for (tier, name) in [
        (Tier::Free, "catalog-free.json"),
        (Tier::Pro, "catalog-pro.json"),
    ] {
        let catalog = compiled(tier);
        assert_eq!(to_canonical_json(&catalog).unwrap(), dist(name));
        assert_eq!(catalog.tier, tier);
        assert_eq!(catalog.profiles, source.profiles);
        assert_eq!(catalog.revoked_licenses, source.revoked_licenses);
        let expected: HashSet<&str> = entries
            .iter()
            .filter(|entry| tier == Tier::Pro || entry.tier == Tier::Free)
            .map(|entry| entry.id.as_str())
            .collect();
        for entry in &catalog.entries {
            let from_toml = entries.iter().find(|e| e.id == entry.id).unwrap();
            assert_eq!(entry, from_toml);
        }
        let ids: HashSet<&str> = catalog.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, expected);
    }
}

#[test]
fn one_changed_byte_fails_verification() {
    let mut json = dist("catalog-pro.json");
    let signature = String::from_utf8(dist("catalog-pro.json.sig")).unwrap();
    let ring = test_key_ring().unwrap();
    assert!(verify_catalog(&json, &signature, &ring).is_ok());
    let middle = json.len() / 2;
    json[middle] ^= 0x01;
    assert!(verify_catalog(&json, &signature, &ring).is_err());
}

#[test]
fn committed_fixtures_match_a_fresh_build() {
    let fixtures = fixtures_dir();
    let outputs = build(&fixtures).unwrap();
    let changed = diff(&fixtures, &outputs).unwrap();
    assert!(
        changed.is_empty(),
        "run `cargo run -p svalbard-fixtures -- build`, these differ: {changed:?}"
    );
    let total: usize = outputs.values().map(Vec::len).sum();
    assert!(total < 1024 * 1024, "fixtures take {total} bytes");
}

#[test]
fn every_runner_and_tested_profile_resolves_in_both_tiers() {
    for tier in [Tier::Free, Tier::Pro] {
        let catalog = compiled(tier);
        let profiles: HashSet<&str> = catalog.profiles.iter().map(|p| p.id.as_str()).collect();
        let runners: HashSet<&str> = catalog
            .entries
            .iter()
            .filter(|entry| entry.slot == Slot::Runner)
            .filter(|entry| match &entry.variants {
                Variants::Platform(variants) => variants.iter().any(|v| !v.platforms.is_empty()),
                Variants::Hardware(_) => false,
            })
            .map(|entry| entry.id.as_str())
            .collect();
        for entry in &catalog.entries {
            let Variants::Hardware(variants) = &entry.variants else {
                continue;
            };
            for variant in variants {
                for runner in &variant.runners {
                    assert!(
                        runners.contains(runner.as_str()),
                        "{} needs {runner}",
                        entry.id
                    );
                }
                for profile in &variant.tested_profiles {
                    assert!(
                        profiles.contains(profile.as_str()),
                        "{} names {profile}",
                        entry.id
                    );
                }
            }
        }
    }
}

#[test]
fn catalog_covers_what_later_milestones_test() {
    let catalog = compiled(Tier::Pro);
    let slots: HashSet<Slot> = catalog.entries.iter().map(|e| e.slot).collect();
    assert_eq!(slots.len(), 10, "every slot has an entry");
    for entry in &catalog.entries {
        if let Variants::Hardware(variants) = &entry.variants {
            assert!(variants.len() >= 2, "{} needs two variants", entry.id);
        }
    }
    let has = |check: fn(&Entry) -> bool| catalog.entries.iter().any(check);
    assert!(has(|e| e.status == Status::Deprecated));
    assert!(has(|e| e.status == Status::Vanished));
    assert!(has(|e| e.tier == Tier::Free) && has(|e| e.tier == Tier::Pro));
    assert!(has(|e| e.languages.is_some()));
    assert!(has(|e| e.region.is_some()));
    assert!(
        catalog
            .entries
            .iter()
            .flat_map(file_sizes)
            .any(|size| size >= 256 * 1024)
    );

    let revoked = LicenseKey::parse(REVOKED_TEST_KEY).unwrap();
    let valid = LicenseKey::parse(VALID_TEST_KEY).unwrap();
    assert!(catalog.is_revoked(&revoked.hash()));
    assert!(!catalog.is_revoked(&valid.hash()));
}

fn file_sizes(entry: &Entry) -> Vec<u64> {
    match &entry.variants {
        Variants::Hardware(variants) => variants
            .iter()
            .flat_map(|v| v.files.iter().map(|f| f.size))
            .collect(),
        Variants::Platform(variants) => variants
            .iter()
            .flat_map(|v| v.platforms.iter())
            .flat_map(|b| b.files.iter().map(|f| f.size))
            .collect(),
    }
}
