//! One file: resume from `.svalbard/partial/<sha256>`, hash while streaming, and move into
//! place only when size and sha256 match.

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, RANGE};
use sha2::{Digest, Sha256};
use tokio::fs::{self, File, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{Event, EventSink, FileError, PARTIAL_DIR};

/// A file to download, with its kit-relative destination.
#[derive(Debug, Clone)]
pub(crate) struct Job {
    pub path: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// Read buffer for hashing a partial file.
const BUFFER: usize = 1 << 20;
/// Received bytes are written in blocks of this size. A killed sync loses at most this much.
const WRITE_BLOCK: usize = 64 << 10;

/// Downloads `job` into the kit, retrying failures that may pass on a second attempt.
pub(crate) async fn download(
    client: &reqwest::Client,
    kit: &Path,
    job: &Job,
    retries: u32,
    retry_delay: Duration,
    events: &EventSink,
) -> Result<(), FileError> {
    let mut attempt = 0;
    loop {
        match attempt_once(client, kit, job, events).await {
            Ok(()) => return Ok(()),
            Err(error) if error.is_retryable() && attempt < retries => {
                attempt += 1;
                events(Event::Retry {
                    path: job.path.clone(),
                    attempt,
                    error: error.to_string(),
                });
                tokio::time::sleep(retry_delay * attempt).await;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn attempt_once(
    client: &reqwest::Client,
    kit: &Path,
    job: &Job,
    events: &EventSink,
) -> Result<(), FileError> {
    let partial_dir = kit.join(PARTIAL_DIR);
    fs::create_dir_all(&partial_dir).await?;
    let partial = partial_dir.join(&job.sha256);

    let mut hasher = Sha256::new();
    let mut have = match fs::metadata(&partial).await {
        Ok(meta) if meta.len() <= job.size => hash_into(&partial, &mut hasher).await?,
        Ok(_) => {
            fs::remove_file(&partial).await?;
            0
        }
        Err(error) if error.kind() == ErrorKind::NotFound => 0,
        Err(error) => return Err(error.into()),
    };

    if have < job.size {
        let mut request = client.get(&job.url);
        if have > 0 {
            request = request.header(RANGE, format!("bytes={have}-"));
        }
        let mut response = request.send().await?;
        let status = response.status();
        let resumed = match status {
            StatusCode::OK => {
                hasher = Sha256::new();
                have = 0;
                false
            }
            StatusCode::PARTIAL_CONTENT if have > 0 && range_start(&response) == Some(have) => true,
            StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE => {
                // The partial file does not match what the server has: start over.
                let _ = fs::remove_file(&partial).await;
                return Err(FileError::Http(status));
            }
            _ => return Err(FileError::Http(status)),
        };

        events(Event::Start {
            path: job.path.clone(),
            size: job.size,
            resume_from: have,
        });
        let mut file = if resumed {
            OpenOptions::new().append(true).open(&partial).await?
        } else {
            File::create(&partial).await?
        };
        let mut pending = Vec::with_capacity(WRITE_BLOCK);
        // Bytes received before a cut still reach the partial file, so the next attempt
        // resumes after them.
        let received = loop {
            let chunk = match response.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => break Ok(()),
                Err(error) => break Err(FileError::from(error)),
            };
            have += chunk.len() as u64;
            if have > job.size {
                drop(file);
                let _ = fs::remove_file(&partial).await;
                return Err(FileError::Size {
                    expected: job.size,
                    actual: have,
                });
            }
            hasher.update(&chunk);
            pending.extend_from_slice(&chunk);
            if pending.len() >= WRITE_BLOCK {
                file.write_all(&pending).await?;
                pending.clear();
            }
            events(Event::Bytes(chunk.len() as u64));
        };
        file.write_all(&pending).await?;
        file.sync_all().await?;
        received?;
        if have < job.size {
            return Err(FileError::Network(format!(
                "connection ended after {have} of {} bytes",
                job.size
            )));
        }
    }

    let actual = hex(&hasher.finalize());
    if actual != job.sha256 {
        let _ = fs::remove_file(&partial).await;
        return Err(FileError::Hash {
            expected: job.sha256.clone(),
            actual,
        });
    }
    let dest = kit.join(&job.path);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::rename(&partial, &dest).await?;
    Ok(())
}

/// The first byte of a `206` response's `Content-Range`.
fn range_start(response: &reqwest::Response) -> Option<u64> {
    let value = response.headers().get(CONTENT_RANGE)?.to_str().ok()?;
    let (start, _) = value.strip_prefix("bytes ")?.split_once('-')?;
    start.parse().ok()
}

/// Feeds the whole file to `hasher` and returns its length.
async fn hash_into(path: &Path, hasher: &mut Sha256) -> std::io::Result<u64> {
    let mut file = File::open(path).await?;
    let mut buffer = vec![0; BUFFER];
    let mut len = 0;
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            return Ok(len);
        }
        hasher.update(&buffer[..read]);
        len += read as u64;
    }
}

/// The lowercase hex sha256 of a file, or `None` when it does not exist.
pub(crate) async fn sha256_file(path: &Path) -> std::io::Result<Option<String>> {
    let mut hasher = Sha256::new();
    match hash_into(path, &mut hasher).await {
        Ok(_) => Ok(Some(hex(&hasher.finalize()))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}
