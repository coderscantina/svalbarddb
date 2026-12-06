use std::collections::HashMap;
use std::future::IntoFuture;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use svalbard_schema::{Catalog, Tier};
use tokio::sync::oneshot;

use crate::{COMMITTED_BASE, Error, compile, fixtures_dir, licensing, test_signing_key};

/// A failure the server injects for one path until cleared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fault {
    /// `404`.
    NotFound,
    /// Correct headers, body paced to roughly this rate.
    Slow { bytes_per_sec: u64 },
    /// Correct headers, then the connection closes after this many body bytes.
    Truncate { after_bytes: u64 },
    /// Same length, one byte flipped, so the sha256 check fails.
    Corrupt,
    /// `500`.
    ServerError,
}

/// Serves `fixtures/` on 127.0.0.1 from a background thread until dropped.
///
/// Routes: `GET /files/<path>`, `GET /catalog-<tier>.json` and `.json.sig`, and
/// `POST /_fault` with `{"path": "/files/...", "fault": {"kind": "slow", "bytes_per_sec": 1024}}`
/// (`"fault": null` clears it). Tests can serve their own bodies with
/// [`publish`](Self::publish). Paths in [`inject`](Self::inject), [`clear`](Self::clear) and
/// [`hits`](Self::hits) are URL paths such as `/catalog-free.json`; full URLs on this server
/// work too. `POST /v1/activate`, `/v1/deactivate` and `/v1/catalog-url` are a fake licensing
/// API, see
/// [`api_url`](Self::api_url).
pub struct FixtureServer {
    base_url: String,
    shared: Arc<Shared>,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    files_dir: PathBuf,
    /// Catalog and signature bodies by URL path.
    catalogs: HashMap<String, Bytes>,
    /// Bodies tests put up with [`FixtureServer::publish`], by URL path. They win over
    /// catalogs and files.
    published: Mutex<HashMap<String, Bytes>>,
    faults: Mutex<HashMap<String, Fault>>,
    hits: Mutex<HashMap<String, u64>>,
}

impl FixtureServer {
    /// Starts on a free port. The catalogs it serves point at its own base URL and are
    /// re-signed with the test key.
    pub fn start() -> Result<Self, Error> {
        Self::start_on(0)
    }

    /// Starts on `port`. On 8765 the committed catalog bytes are served unchanged.
    pub fn start_on(port: u16) -> Result<Self, Error> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(Error::Server)?;
        listener.set_nonblocking(true).map_err(Error::Server)?;
        let base_url = format!("http://{}", listener.local_addr().map_err(Error::Server)?);
        let shared = Arc::new(Shared {
            files_dir: fixtures_dir().join("files"),
            catalogs: load_catalogs(&base_url)?,
            published: Mutex::default(),
            faults: Mutex::default(),
            hits: Mutex::default(),
        });
        let app = Router::new()
            .route("/_fault", post(set_fault))
            .route("/{*path}", get(serve_path))
            .with_state(Arc::clone(&shared))
            .merge(licensing::router(test_signing_key()?, base_url.clone()));

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(Error::Server)?;
        let listener = {
            let _context = runtime.enter();
            tokio::net::TcpListener::from_std(listener).map_err(Error::Server)?
        };
        let (shutdown, stop) = oneshot::channel();
        // Dropping the runtime at the end of the thread also ends open connections, so a
        // slow transfer never holds up shutdown.
        let thread = std::thread::spawn(move || {
            runtime.block_on(async {
                tokio::select! {
                    _ = axum::serve(listener, app).into_future() => {}
                    _ = stop => {}
                }
            });
        });
        Ok(Self {
            base_url,
            shared,
            shutdown: Some(shutdown),
            thread: Some(thread),
        })
    }

    /// For example `http://127.0.0.1:52731`, without a trailing slash.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Base URL of the fake licensing API, `<base_url>/v1`.
    pub fn api_url(&self) -> String {
        format!("{}/v1", self.base_url)
    }

    /// URL of `catalog-<tier>.json`. Its signature is at the same URL plus `.sig`.
    pub fn catalog_url(&self, tier: Tier) -> String {
        format!("{}{}", self.base_url, catalog_path(tier))
    }

    /// Serves `body` at `path` from now on, in place of any catalog or file there. For a
    /// catalog revision or a release manifest a test signs itself.
    pub fn publish(&self, path: &str, body: impl Into<Bytes>) {
        let key = self.key(path);
        lock(&self.shared.published).insert(key, body.into());
    }

    pub fn inject(&self, path: &str, fault: Fault) {
        let key = self.key(path);
        lock(&self.shared.faults).insert(key, fault);
    }

    pub fn clear(&self, path: &str) {
        lock(&self.shared.faults).remove(&self.key(path));
    }

    /// GET and HEAD requests received for `path`, including failed ones.
    pub fn hits(&self, path: &str) -> u64 {
        lock(&self.shared.hits)
            .get(&self.key(path))
            .copied()
            .unwrap_or(0)
    }

    fn key(&self, path: &str) -> String {
        path.strip_prefix(&self.base_url).unwrap_or(path).to_owned()
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn catalog_path(tier: Tier) -> &'static str {
    match tier {
        Tier::Free => "/catalog-free.json",
        Tier::Pro => "/catalog-pro.json",
    }
}

/// Reads the committed catalogs. When `base_url` is not the committed base, their file URLs
/// are rewritten to `base_url` and the catalogs are signed again with the test key.
fn load_catalogs(base_url: &str) -> Result<HashMap<String, Bytes>, Error> {
    let dist = fixtures_dir().join("catalog/dist");
    let mut catalogs = HashMap::new();
    for tier in [Tier::Free, Tier::Pro] {
        let path = catalog_path(tier);
        let json_path = dist.join(&path[1..]);
        let sig_path = dist.join(format!("{}.sig", &path[1..]));
        let mut json = std::fs::read(&json_path).map_err(|source| Error::Io {
            path: json_path,
            source,
        })?;
        let mut signature = std::fs::read(&sig_path).map_err(|source| Error::Io {
            path: sig_path,
            source,
        })?;
        if base_url != COMMITTED_BASE {
            let mut catalog: Catalog = serde_json::from_slice(&json)?;
            for entry in &mut catalog.entries {
                for file in compile::files_mut(entry) {
                    if let Some(rest) = file.url.strip_prefix(COMMITTED_BASE) {
                        file.url = format!("{base_url}{rest}");
                    }
                }
            }
            let (signed, sig) = svalbard_schema::sign_catalog(&catalog, &test_signing_key()?)?;
            json = signed;
            signature = sig.into_bytes();
        }
        catalogs.insert(path.to_owned(), Bytes::from(json));
        catalogs.insert(format!("{path}.sig"), Bytes::from(signature));
    }
    Ok(catalogs)
}

#[derive(Deserialize)]
struct FaultRequest {
    path: String,
    fault: Option<Fault>,
}

async fn set_fault(State(shared): State<Arc<Shared>>, body: Bytes) -> Response {
    let request: FaultRequest = match serde_json::from_slice(&body) {
        Ok(request) => request,
        Err(error) => return (StatusCode::BAD_REQUEST, format!("{error}\n")).into_response(),
    };
    let mut faults = lock(&shared.faults);
    match request.fault {
        Some(fault) => faults.insert(request.path, fault),
        None => faults.remove(&request.path),
    };
    StatusCode::NO_CONTENT.into_response()
}

async fn serve_path(State(shared): State<Arc<Shared>>, uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path();
    *lock(&shared.hits).entry(path.to_owned()).or_default() += 1;
    let fault = lock(&shared.faults).get(path).copied();
    match fault {
        Some(Fault::NotFound) => return StatusCode::NOT_FOUND.into_response(),
        Some(Fault::ServerError) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        _ => {}
    }
    let Some(mut body) = shared.load(path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if fault == Some(Fault::Corrupt) && !body.is_empty() {
        let mut bytes = body.to_vec();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        body = Bytes::from(bytes);
    }

    let len = body.len();
    let range = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let (status, range) = match parse_range(range, len) {
        RangeRequest::Full => (StatusCode::OK, 0..len),
        RangeRequest::Partial(range) => (StatusCode::PARTIAL_CONTENT, range),
        RangeRequest::Unsatisfiable => {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{len}"))],
            )
                .into_response();
        }
    };

    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    response_headers.insert(header::CONTENT_LENGTH, HeaderValue::from(range.len()));
    let content_type = if path.ends_with(".json") {
        "application/json"
    } else {
        "application/octet-stream"
    };
    response_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if status == StatusCode::PARTIAL_CONTENT {
        let content_range = format!("bytes {}-{}/{len}", range.start, range.end - 1);
        if let Ok(value) = HeaderValue::from_str(&content_range) {
            response_headers.insert(header::CONTENT_RANGE, value);
        }
    }

    let body = body.slice(range);
    let body = match fault {
        Some(Fault::Slow { bytes_per_sec }) => paced(body, bytes_per_sec),
        Some(Fault::Truncate { after_bytes }) => truncated(body, after_bytes),
        _ => Body::from(body),
    };
    (status, response_headers, body).into_response()
}

impl Shared {
    async fn load(&self, path: &str) -> Option<Bytes> {
        if let Some(body) = lock(&self.published).get(path) {
            return Some(body.clone());
        }
        if let Some(catalog) = self.catalogs.get(path) {
            return Some(catalog.clone());
        }
        let relative = path.strip_prefix("/files/")?;
        if relative
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
        {
            return None;
        }
        tokio::fs::read(self.files_dir.join(relative))
            .await
            .ok()
            .map(Bytes::from)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RangeRequest {
    Full,
    Partial(Range<usize>),
    Unsatisfiable,
}

/// Single ranges only. Multiple ranges and malformed headers get the full body, which
/// RFC 9110 allows.
fn parse_range(header: Option<&str>, len: usize) -> RangeRequest {
    let Some(spec) = header.and_then(|value| value.trim().strip_prefix("bytes=")) else {
        return RangeRequest::Full;
    };
    if spec.contains(',') {
        return RangeRequest::Full;
    }
    let Some((start, end)) = spec.trim().split_once('-') else {
        return RangeRequest::Full;
    };
    let partial = |range: Range<usize>| {
        if range.start >= len || range.is_empty() {
            RangeRequest::Unsatisfiable
        } else {
            RangeRequest::Partial(range)
        }
    };
    match (start.parse::<usize>(), end.parse::<usize>()) {
        (Ok(start), Ok(end)) if start <= end => partial(start..len.min(end.saturating_add(1))),
        (Ok(start), Err(_)) if end.is_empty() => partial(start..len),
        (Err(_), Ok(suffix)) if start.is_empty() => partial(len.saturating_sub(suffix)..len),
        _ => RangeRequest::Full,
    }
}

/// Sends a tenth of `bytes_per_sec` every 100 ms.
fn paced(body: Bytes, bytes_per_sec: u64) -> Body {
    let chunk = usize::try_from(bytes_per_sec / 10)
        .unwrap_or(usize::MAX)
        .max(1);
    let chunks: Vec<Bytes> = (0..body.len())
        .step_by(chunk)
        .map(|start| body.slice(start..body.len().min(start + chunk)))
        .collect();
    let stream = futures_util::stream::unfold(chunks.into_iter(), |mut chunks| async move {
        let chunk = chunks.next()?;
        tokio::time::sleep(Duration::from_millis(100)).await;
        Some((Ok::<_, std::io::Error>(chunk), chunks))
    });
    Body::from_stream(stream)
}

/// Sends the first `after_bytes`, then fails the body so the server drops the connection.
fn truncated(body: Bytes, after_bytes: u64) -> Body {
    let cut = usize::try_from(after_bytes).unwrap_or(usize::MAX);
    if cut >= body.len() {
        return Body::from(body);
    }
    let head = body.slice(..cut);
    // The pause lets hyper flush the headers and the first bytes before the error aborts
    // the connection.
    let stream = futures_util::stream::once(async move { Ok(head) }).chain(
        futures_util::stream::once(async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Err(std::io::Error::other("truncated by fixture fault"))
        }),
    );
    Body::from_stream(stream)
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
