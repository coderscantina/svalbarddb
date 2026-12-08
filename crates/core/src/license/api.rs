//! HTTP client for the licensing API in `docs/contracts/entitlement.md`.

use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use svalbard_schema::{LicenseKey, Timestamp, TokenFile};

use super::{ActiveDevices, Device, Error};

/// The production licensing API.
pub const DEFAULT_API_URL: &str = "https://api.svalbarddb.com/v1";

/// The licensing API at one base URL, such as [`DEFAULT_API_URL`] or a fixture server's.
pub struct Api {
    base_url: String,
    http: Client,
}

#[derive(Serialize)]
struct ActivateBody<'a> {
    key: String,
    device_id: &'a str,
    device_label: &'a str,
}

#[derive(Serialize)]
struct DeactivateBody<'a> {
    key: String,
    device_id: &'a str,
}

#[derive(Serialize)]
struct CatalogUrlBody<'a> {
    token: &'a TokenFile,
}

/// Where to download the Pro catalog until `expires_at`: short-lived signed URLs for the
/// catalog and its signature.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatalogUrl {
    pub url: String,
    pub sig_url: String,
    pub expires_at: Timestamp,
}

/// `{ "error", "message" }`, plus `active_devices` and `devices` on `409 device_limit`.
#[derive(Deserialize)]
struct ErrorBody {
    error: String,
    message: String,
    #[serde(default)]
    active_devices: Vec<String>,
    devices: Option<Vec<Device>>,
}

impl Api {
    pub fn new(base_url: &str) -> Result<Self, Error> {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("svalbard/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            http,
        })
    }

    /// `POST /activate`: a fresh token for this device. An already active device gets a new
    /// token without taking another slot.
    pub fn activate(
        &self,
        key: &LicenseKey,
        device_id: &str,
        device_label: &str,
    ) -> Result<TokenFile, Error> {
        let body = ActivateBody {
            key: key.to_string(),
            device_id,
            device_label,
        };
        let response = self.post("activate", &body)?;
        if response.status() != StatusCode::CREATED {
            return Err(api_error(response));
        }
        Ok(response.json()?)
    }

    /// `POST /deactivate`: frees the slot of any device of the key. Succeeds for a device that is not active.
    pub fn deactivate(&self, key: &LicenseKey, device_id: &str) -> Result<(), Error> {
        let body = DeactivateBody {
            key: key.to_string(),
            device_id,
        };
        let response = self.post("deactivate", &body)?;
        if response.status() != StatusCode::NO_CONTENT {
            return Err(api_error(response));
        }
        Ok(())
    }

    /// `POST /catalog-url`: signed URLs for the Pro catalog, for a valid, unrevoked token.
    /// A revoked license answers `403 license_revoked`.
    pub fn catalog_url(&self, token: &TokenFile) -> Result<CatalogUrl, Error> {
        let response = self.post("catalog-url", &CatalogUrlBody { token })?;
        if response.status() != StatusCode::OK {
            return Err(api_error(response));
        }
        Ok(response.json()?)
    }

    fn post(&self, path: &str, body: &impl Serialize) -> Result<Response, Error> {
        Ok(self
            .http
            .post(format!("{}/{path}", self.base_url))
            .json(body)
            .send()?)
    }
}

fn api_error(response: Response) -> Error {
    let status = response.status().as_u16();
    match response.json::<ErrorBody>() {
        Ok(body) if body.error == "device_limit" => Error::DeviceLimit {
            devices: body.devices.map_or_else(
                || ActiveDevices::Labels(body.active_devices),
                ActiveDevices::Listed,
            ),
        },
        Ok(body) => Error::Api {
            status,
            code: body.error,
            message: body.message,
        },
        Err(_) => Error::Api {
            status,
            code: "unexpected_response".to_owned(),
            message: format!("the licensing API answered HTTP {status}"),
        },
    }
}
