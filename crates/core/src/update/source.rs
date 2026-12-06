//! Where an update gets its catalog: a URL for free kits, the licensing API's signed URLs for
//! Pro kits.

use std::path::Path;

use svalbard_schema::{Tier, Timestamp};

use super::UpdateError;
use crate::catalog::{self, DEFAULT_CATALOG_URL, Signed};
use crate::license::{self, Api};
use crate::trust;

/// How [`fetch_catalog`] finds the catalog.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    /// A catalog URL with its signature at the same URL plus `.sig`. Without it, a free kit
    /// uses [`DEFAULT_CATALOG_URL`] and a Pro kit asks the licensing API.
    pub catalog_url: Option<&'a str>,
    /// The licensing API base URL, such as [`license::DEFAULT_API_URL`].
    pub api_url: &'a str,
    /// The config dir that may hold this machine's entitlement.
    pub config_dir: &'a Path,
}

/// Downloads and verifies the catalog for a kit of `tier`.
///
/// For Pro, the entitlement comes from the config dir, else from the kit, so a machine that
/// never activated updates with the token copied onto the drive. A license the kit's cached
/// catalog lists as revoked, or that the API answers `license_revoked` for, is
/// [`UpdateError::Revoked`].
pub async fn fetch_catalog(
    client: &reqwest::Client,
    kit: &Path,
    tier: Tier,
    source: &Source<'_>,
) -> Result<Signed, UpdateError> {
    let signed = match (tier, source.catalog_url) {
        (_, Some(url)) => catalog::fetch(client, url).await?,
        (Tier::Free, None) => catalog::fetch(client, DEFAULT_CATALOG_URL).await?,
        (Tier::Pro, None) => {
            let (token, entitlement) = license::pro_token(
                source.config_dir,
                Some(kit),
                &trust::key_ring(),
                Timestamp::now(),
            )?
            .ok_or(UpdateError::NoEntitlement)?;
            let cached = catalog::cached(kit, Tier::Pro);
            if cached.is_ok_and(|cached| cached.catalog.is_revoked(&entitlement.license_hash)) {
                return Err(UpdateError::Revoked);
            }
            // The licensing client is blocking, so it runs off the async workers.
            let api_url = source.api_url.to_owned();
            let urls = tokio::task::spawn_blocking(move || Api::new(&api_url)?.catalog_url(&token))
                .await
                .expect("the licensing call does not panic")
                .map_err(|error| match error {
                    license::Error::Api { code, .. } if code == "license_revoked" => {
                        UpdateError::Revoked
                    }
                    error => error.into(),
                })?;
            catalog::fetch_signed(client, &urls.url, &urls.sig_url).await?
        }
    };
    if signed.catalog.tier != tier {
        return Err(UpdateError::Tier {
            lock: tier,
            catalog: signed.catalog.tier,
        });
    }
    Ok(signed)
}
