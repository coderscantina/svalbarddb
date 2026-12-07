//! Readers ignore unknown fields so older builds keep working. Curator sources are checked
//! the other way: any key the types do not read is a typo.

use serde::Serialize;
use serde_json::Value;

/// The keys of `source` that `typed`, parsed from it, does not carry, as JSON pointers.
/// Keys holding an empty array or object count as known, since optional fields skip
/// serializing when empty.
pub fn unknown_keys<T: Serialize>(
    typed: &T,
    source: &Value,
) -> Result<Vec<String>, serde_json::Error> {
    let mut unknown = Vec::new();
    walk(
        source,
        &serde_json::to_value(typed)?,
        String::new(),
        &mut unknown,
    );
    Ok(unknown)
}

fn walk(source: &Value, known: &Value, path: String, unknown: &mut Vec<String>) {
    match (source, known) {
        (Value::Object(source), Value::Object(known)) => {
            for (key, value) in source {
                let child = format!("{path}/{key}");
                match known.get(key) {
                    Some(known) => walk(value, known, child, unknown),
                    None if is_empty(value) => {}
                    None => unknown.push(child),
                }
            }
        }
        (Value::Array(source), Value::Array(known)) => {
            for (index, (value, known)) in source.iter().zip(known).enumerate() {
                walk(value, known, format!("{path}/{index}"), unknown);
            }
        }
        _ => {}
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::CatalogProfile;

    #[test]
    fn reports_keys_the_type_drops() {
        let source = json!({
            "id": "mac", "label": "Mac", "platform": "macos-arm64", "ram_gb": 24,
            "unified_gb": 24, "gpu": "apple", "vram_gbb": 16, "tags": []
        });
        let typed: CatalogProfile = serde_json::from_value(source.clone()).unwrap();
        assert_eq!(unknown_keys(&typed, &source).unwrap(), ["/vram_gbb"]);
    }
}
