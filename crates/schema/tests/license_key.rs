use svalbard_schema::{Catalog, LicenseKey};

const ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn sample_keys() -> Vec<LicenseKey> {
    let mut rng = rand::rng();
    let mut keys: Vec<LicenseKey> = (0..20).map(|_| LicenseKey::generate(&mut rng)).collect();
    keys.push(LicenseKey::parse("SVAL-0000-0000-0000").expect("all zero key is valid"));
    keys
}

/// The 12 symbols after the `SVAL-` prefix, hyphens removed.
fn symbols(key: &LicenseKey) -> Vec<char> {
    key.to_string()[5..].chars().filter(|&c| c != '-').collect()
}

fn format(symbols: &[char]) -> String {
    let body: String = symbols.iter().collect();
    format!("SVAL-{}-{}-{}", &body[0..4], &body[4..8], &body[8..12])
}

#[test]
fn generate_display_parse_round_trips() {
    for key in sample_keys() {
        let text = key.to_string();
        assert_eq!(text.len(), 19);
        assert!(text.starts_with("SVAL-"));
        assert_eq!(LicenseKey::parse(&text).expect("own output parses"), key);
    }
}

#[test]
fn parse_normalizes_input() {
    let key = LicenseKey::parse("SVAL-1000-0000-0007").expect("valid key");
    for input in [
        "sval-1000-0000-0007",
        "  SVAL100000000007\n",
        "SVAL-I000-0000-0007",
        "sval-l0o0-OOOO-ooo7",
        "SVAL1000-00000007",
    ] {
        assert_eq!(LicenseKey::parse(input).expect(input), key, "{input}");
    }
    for input in [
        "1000-0000-0007",
        "SVAL-1000-0000-000",
        "SVAL-1000-0000-00070",
        "SVAL-U000-0000-0007",
    ] {
        assert!(LicenseKey::parse(input).is_err(), "{input}");
    }
}

#[test]
fn every_single_substitution_fails() {
    for key in sample_keys() {
        let original = symbols(&key);
        for position in 0..original.len() {
            for replacement in ALPHABET.chars().filter(|&c| c != original[position]) {
                let mut changed = original.clone();
                changed[position] = replacement;
                assert!(
                    LicenseKey::parse(&format(&changed)).is_err(),
                    "{}",
                    format(&changed)
                );
            }
        }
    }
}

#[test]
fn every_adjacent_transposition_fails() {
    for key in sample_keys() {
        let original = symbols(&key);
        for position in 0..original.len() - 1 {
            if original[position] == original[position + 1] {
                continue;
            }
            let mut changed = original.clone();
            changed.swap(position, position + 1);
            assert!(
                LicenseKey::parse(&format(&changed)).is_err(),
                "{}",
                format(&changed)
            );
        }
    }
}

#[test]
fn hash_is_sha256_of_the_canonical_form() {
    let key = LicenseKey::parse("sval-1000-0000-0007").expect("valid key");
    assert_eq!(
        key.hash(),
        "6881a3d4b209430fc3a5e1e6a801900a55c38713fdf65c053ae75d1110ecb39d"
    );
    let mut catalog: Catalog =
        serde_json::from_str(include_str!("data/catalog.json")).expect("catalog example");
    assert!(!catalog.is_revoked(&key.hash()));
    catalog.revoked_licenses.push(key.hash());
    assert!(catalog.is_revoked(&key.hash()));
}
