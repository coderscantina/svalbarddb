//! The signed catalog: fetch it, verify it against the built-in keys, and cache it on the kit
//! so commands that run offline read the same verified catalog.

use std::path::{Path, PathBuf};

use svalbard_schema::{Catalog, Tier};

use crate::sync::write_atomic;
use crate::trust;

/// The free catalog. Provisional: the domain is not deployed yet.
pub const DEFAULT_CATALOG_URL: &str = "https://catalog.svalbarddb.com/catalog-free.json";

/// Download errors name the URL without its query string: a signed Pro catalog URL carries its
/// signature there, and error messages end up in terminals and bug reports.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("downloading {url}: {source}")]
    Fetch { url: String, source: reqwest::Error },
    #[error("downloading {url}: HTTP {status}")]
    Status {
        url: String,
        status: reqwest::StatusCode,
    },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the catalog failed verification: {0}")]
    Verify(#[from] svalbard_schema::Error),
}

/// A verified catalog with the exact bytes and signature it was verified from.
#[derive(Debug, Clone)]
pub struct Signed {
    pub catalog: Catalog,
    pub bytes: Vec<u8>,
    pub signature: String,
}

/// Checks the signature against the built-in keys before parsing.
pub fn verify(bytes: Vec<u8>, signature: String) -> Result<Signed, CatalogError> {
    let catalog = svalbard_schema::verify_catalog(&bytes, &signature, &trust::key_ring())?;
    Ok(Signed {
        catalog,
        bytes,
        signature,
    })
}

/// Downloads `url` and `<url>.sig` and verifies them.
pub async fn fetch(client: &reqwest::Client, url: &str) -> Result<Signed, CatalogError> {
    fetch_signed(client, url, &format!("{url}.sig")).await
}

/// Downloads the catalog and its signature from separate URLs and verifies them. Signed
/// CloudFront URLs for the Pro catalog carry a query string, so the signature URL cannot be
/// derived from the catalog URL.
pub async fn fetch_signed(
    client: &reqwest::Client,
    url: &str,
    sig_url: &str,
) -> Result<Signed, CatalogError> {
    let bytes = get(client, url).await?;
    let signature = String::from_utf8_lossy(&get(client, sig_url).await?).into_owned();
    verify(bytes, signature)
}

async fn get(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, CatalogError> {
    let shown = url.split_once('?').map_or(url, |(base, _)| base);
    let fetch = |source: reqwest::Error| CatalogError::Fetch {
        url: shown.to_owned(),
        source: source.without_url(),
    };
    let response = client.get(url).send().await.map_err(fetch)?;
    if !response.status().is_success() {
        return Err(CatalogError::Status {
            url: shown.to_owned(),
            status: response.status(),
        });
    }
    Ok(response.bytes().await.map_err(fetch)?.to_vec())
}

/// Reads a catalog file and its `.sig` next to it, and verifies them.
pub fn read_verified(path: &Path) -> Result<Signed, CatalogError> {
    let sig_path = sig_path(path);
    let read = |path: &Path| {
        std::fs::read(path).map_err(|source| CatalogError::Io {
            path: path.to_owned(),
            source,
        })
    };
    let bytes = read(path)?;
    let signature = String::from_utf8_lossy(&read(&sig_path)?).into_owned();
    verify(bytes, signature)
}

/// Where a kit caches its catalog: `.svalbard/catalog-<tier>.json`.
pub fn cache_path(kit: &Path, tier: Tier) -> PathBuf {
    let tier = match tier {
        Tier::Free => "free",
        Tier::Pro => "pro",
    };
    kit.join(".svalbard").join(format!("catalog-{tier}.json"))
}

/// The kit's cached catalog, verified again on every read.
pub fn cached(kit: &Path, tier: Tier) -> Result<Signed, CatalogError> {
    read_verified(&cache_path(kit, tier))
}

/// Writes the verified bytes and signature to the kit's cache.
pub fn store(kit: &Path, signed: &Signed) -> Result<(), CatalogError> {
    let path = cache_path(kit, signed.catalog.tier);
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| CatalogError::Io { path, source }
    };
    write_atomic(&path, &signed.bytes).map_err(io(&path))?;
    let sig = sig_path(&path);
    write_atomic(&sig, signed.signature.as_bytes()).map_err(io(&sig))
}

fn sig_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn errors_leave_out_the_signed_query() {
        let server = svalbard_fixtures::FixtureServer::start().unwrap();
        let client = reqwest::Client::new();
        let query = "?Policy=p&Signature=secret&Key-Pair-Id=k";
        let missing = format!("{}/pro/missing.json{query}", server.base_url());
        // Port 9 (discard) has no listener here, so the request fails before any answer.
        let unreachable = format!("http://127.0.0.1:9/catalog-pro.json{query}");

        for url in [missing, unreachable] {
            let error = fetch_signed(&client, &url, &url).await.unwrap_err();
            let message = error.to_string();
            assert!(!message.contains("Signature"), "{message}");
            let base = url.split_once('?').unwrap().0;
            assert!(
                message.contains(&format!("downloading {base}:")),
                "{message}"
            );
        }
    }
}
