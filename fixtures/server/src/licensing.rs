//! A fake licensing API under `/v1`, following `docs/contracts/entitlement.md` and the cloud
//! repo's `docs/licensing.md`: `POST /v1/activate` and `POST /v1/deactivate`, in memory,
//! signing tokens with the test key.
//!
//! [`VALID_TEST_KEY`] activates, [`REVOKED_TEST_KEY`] answers `403 license_revoked` and every
//! other well-formed key `404 unknown_key`.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde::Deserialize;
use serde_json::{Value, json};
use svalbard_schema::{
    Entitlement, LicenseKey, Plan, SigningKey, Tier, Timestamp, sign_entitlement,
};

use crate::server::lock;
use crate::{REVOKED_TEST_KEY, TEST_KEY_ID, VALID_TEST_KEY};

/// Active devices per key, matching the contract.
pub const DEVICE_LIMIT: usize = 5;

struct Licensing {
    signing_key: SigningKey,
    /// Active `(device_id, device_label)` pairs of [`VALID_TEST_KEY`], oldest first.
    active: Mutex<Vec<(String, String)>>,
}

pub(crate) fn router(signing_key: SigningKey) -> Router {
    let state = Arc::new(Licensing {
        signing_key,
        active: Mutex::default(),
    });
    Router::new()
        .route("/v1/activate", post(activate))
        .route("/v1/deactivate", post(deactivate))
        .with_state(state)
}

#[derive(Deserialize)]
struct ActivateRequest {
    key: String,
    device_id: String,
    device_label: String,
}

#[derive(Deserialize)]
struct DeactivateRequest {
    key: String,
    device_id: String,
}

async fn activate(State(state): State<Arc<Licensing>>, body: Bytes) -> Response {
    let Ok(request) = serde_json::from_slice::<ActivateRequest>(&body) else {
        return invalid("The body must be JSON with the documented fields.");
    };
    let label = request.device_label.trim();
    if label.is_empty() || label.chars().count() > 64 {
        return invalid("device_label must be 1 to 64 characters.");
    }
    let (license, device_id) = match known_license(&request.key, &request.device_id) {
        Ok(parsed) => parsed,
        Err(response) => return response,
    };

    let mut active = lock(&state.active);
    match active.iter().position(|(id, _)| *id == device_id) {
        Some(index) => active[index].1 = label.to_owned(),
        None if active.len() >= DEVICE_LIMIT => {
            let labels: Vec<&str> = active.iter().map(|(_, label)| label.as_str()).collect();
            return error(
                StatusCode::CONFLICT,
                "device_limit",
                "This license is active on 5 devices. Deactivate one to continue.",
                Some(json!(labels)),
            );
        }
        None => active.push((device_id.clone(), label.to_owned())),
    }
    drop(active);

    let entitlement = Entitlement {
        v: 1,
        license_hash: license.hash(),
        tier: Tier::Pro,
        plan: Plan::Lifetime,
        device_id,
        device_label: label.to_owned(),
        issued_at: Timestamp::now(),
        expires_at: None,
        key_id: TEST_KEY_ID.to_owned(),
    };
    match sign_entitlement(&entitlement, &state.signing_key) {
        Ok(token) => json_response(StatusCode::CREATED, &json!(token)),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong on our side. Please try again later.",
            None,
        ),
    }
}

async fn deactivate(State(state): State<Arc<Licensing>>, body: Bytes) -> Response {
    let Ok(request) = serde_json::from_slice::<DeactivateRequest>(&body) else {
        return invalid("The body must be JSON with the documented fields.");
    };
    let device_id = match known_license(&request.key, &request.device_id) {
        Ok((_, device_id)) => device_id,
        // Deactivating a revoked license still frees the slot.
        Err(_) if is_key(&request.key, REVOKED_TEST_KEY) => {
            return StatusCode::NO_CONTENT.into_response();
        }
        Err(response) => return response,
    };
    lock(&state.active).retain(|(id, _)| *id != device_id);
    StatusCode::NO_CONTENT.into_response()
}

/// Parses the key and device id, and answers for keys the fake does not activate.
fn known_license(key: &str, device_id: &str) -> Result<(LicenseKey, String), Response> {
    let Ok(license) = LicenseKey::parse(key) else {
        return Err(invalid("key is not a valid license key."));
    };
    let Some(device_id) = parse_uuid(device_id) else {
        return Err(invalid("device_id must be a UUID."));
    };
    if is_key(key, REVOKED_TEST_KEY) {
        return Err(error(
            StatusCode::FORBIDDEN,
            "license_revoked",
            "This license has been revoked.",
            None,
        ));
    }
    if !is_key(key, VALID_TEST_KEY) {
        return Err(error(
            StatusCode::NOT_FOUND,
            "unknown_key",
            "This license key does not exist.",
            None,
        ));
    }
    Ok((license, device_id))
}

fn is_key(input: &str, known: &str) -> bool {
    match (LicenseKey::parse(input), LicenseKey::parse(known)) {
        (Ok(input), Ok(known)) => input == known,
        _ => false,
    }
}

/// A hyphenated UUID, lowercased.
fn parse_uuid(input: &str) -> Option<String> {
    let id = input.trim().to_ascii_lowercase();
    let groups: Vec<&str> = id.split('-').collect();
    let lengths: Vec<usize> = groups.iter().map(|group| group.len()).collect();
    (lengths == [8, 4, 4, 4, 12]
        && groups
            .iter()
            .all(|group| group.bytes().all(|b| b.is_ascii_hexdigit())))
    .then_some(id)
}

fn invalid(message: &str) -> Response {
    error(StatusCode::BAD_REQUEST, "invalid_request", message, None)
}

fn error(status: StatusCode, code: &str, message: &str, active_devices: Option<Value>) -> Response {
    let mut body = json!({ "error": code, "message": message });
    if let Some(devices) = active_devices {
        body["active_devices"] = devices;
    }
    json_response(status, &body)
}

fn json_response(status: StatusCode, body: &Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uuids() {
        assert_eq!(
            parse_uuid("6F9619FF-8B86-D011-B42D-00C04FC964FF").as_deref(),
            Some("6f9619ff-8b86-d011-b42d-00c04fc964ff")
        );
        assert_eq!(parse_uuid("6f9619ff8b86d011b42d00c04fc964ff"), None);
        assert_eq!(parse_uuid("not-a-uuid"), None);
    }
}
