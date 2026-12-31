//! No downloads yet: the web app plays from its server.

use beatseam_core::offline::{BackendError, DownloadError, DownloadRequest, Downloaded, OfflineBackend};

#[derive(Clone, Copy, Default)]
pub struct NoOfflineBackend;

impl OfflineBackend for NoOfflineBackend {
    async fn download(&self, _request: DownloadRequest<'_>) -> Result<Downloaded, DownloadError> {
        Err(DownloadError::Other("Downloads aren't supported in this web app yet".into()))
    }
    async fn read(&self, _file_id: &str) -> Result<Option<Vec<u8>>, BackendError> {
        Ok(None)
    }
    async fn remove(&self, _file_id: &str) -> Result<(), BackendError> {
        Ok(())
    }
    async fn list(&self) -> Result<Vec<(String, u64)>, BackendError> {
        Ok(Vec::new())
    }
}
