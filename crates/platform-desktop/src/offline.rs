//! A filesystem [`OfflineBackend`]: one file per downloaded track under the data directory, fetched with `ureq`
//! and hashed with SHA-256 as it lands (the server's hashes are SHA-256, so the offline index can spot a
//! changed track). A `.id` sidecar next to each blob remembers the original file id, whose characters are not
//! all legal in a file name.

use std::path::PathBuf;

use beatseam_core::offline::{BackendError, DownloadError, DownloadRequest, Downloaded, OfflineBackend};
use sha2::Digest as _;

use crate::offload::offload;

pub struct FsOfflineBackend {
    dir: PathBuf,
    agent: ureq::Agent,
}

impl FsOfflineBackend {
    pub fn new(dir: PathBuf) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        Self { dir, agent }
    }

    fn paths(&self, file_id: &str) -> (PathBuf, PathBuf) {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in file_id.bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        let sanitized: String = file_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
            .take(80)
            .collect();
        let stem = format!("{sanitized}-{hash:016x}");
        (self.dir.join(format!("{stem}.bin")), self.dir.join(format!("{stem}.id")))
    }
}

fn fetch(agent: &ureq::Agent, url: &str, headers: &[(String, String)]) -> Result<Vec<u8>, DownloadError> {
    let mut builder = agent.get(url);
    for (k, v) in headers {
        builder = builder.header(k, v);
    }
    let mut response = builder.call().map_err(|_| DownloadError::Network)?;
    match response.status().as_u16() {
        200..=299 => {}
        401 => return Err(DownloadError::Unauthorized),
        404 => return Err(DownloadError::NotFound),
        status => return Err(DownloadError::Other(format!("server answered {status}"))),
    }
    // ureq stops reading at 10 MB unless told otherwise, which is less than many lossless tracks.
    response.body_mut().with_config().limit(u64::MAX).read_to_vec().map_err(|e| DownloadError::Other(e.to_string()))
}

impl OfflineBackend for FsOfflineBackend {
    async fn download(&self, request: DownloadRequest<'_>) -> Result<Downloaded, DownloadError> {
        if request.signal.is_aborted() {
            return Err(DownloadError::Other("aborted".into()));
        }
        let (agent, url, headers) = (self.agent.clone(), request.url.clone(), request.headers.clone());
        let bytes = offload(move || fetch(&agent, &url, &headers)).await?;
        if request.signal.is_aborted() {
            return Err(DownloadError::Other("aborted".into()));
        }
        (request.on_progress)(bytes.len() as u64);
        let sha256 = format!("{:x}", sha2::Sha256::digest(&bytes));
        let (bin, id) = self.paths(request.file_id);
        if let Some(parent) = bin.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DownloadError::Other(e.to_string()))?;
        }
        std::fs::write(&bin, &bytes).map_err(|e| DownloadError::Other(e.to_string()))?;
        std::fs::write(&id, request.file_id).map_err(|e| DownloadError::Other(e.to_string()))?;
        Ok(Downloaded { size_bytes: bytes.len() as u64, sha256 })
    }

    async fn read(&self, file_id: &str) -> Result<Option<Vec<u8>>, BackendError> {
        let (bin, _) = self.paths(file_id);
        Ok(std::fs::read(bin).ok())
    }

    async fn remove(&self, file_id: &str) -> Result<(), BackendError> {
        let (bin, id) = self.paths(file_id);
        let _ = std::fs::remove_file(bin);
        let _ = std::fs::remove_file(id);
        Ok(())
    }

    async fn list(&self) -> Result<Vec<(String, u64)>, BackendError> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Ok(out) };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "id") {
                continue;
            }
            let Some(file_id) = std::fs::read_to_string(&path).ok().filter(|s| !s.is_empty()) else { continue };
            let bin = path.with_extension("bin");
            let size = std::fs::metadata(&bin).map(|m| m.len()).unwrap_or(0);
            out.push((file_id, size));
        }
        Ok(out)
    }
}

/// The SHA-256 (hex) of everything `source` holds, read on a thread of its own.
pub async fn hash_media(mut source: Box<dyn beatseam_core::audio::MediaBytes>) -> Option<String> {
    crate::offload::offload(move || {
        let mut hasher = sha2::Sha256::new();
        std::io::copy(&mut source, &mut hasher).ok()?;
        Some(format!("{:x}", hasher.finalize()))
    })
    .await
}
