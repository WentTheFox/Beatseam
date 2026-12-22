//! No local folders and no downloads yet: the web app is the server's library.

use beatseam_core::file_access::{CallOptions, DirectoryEntry, FileAccess, FileAccessError, FileRef, GrantedRoot, RootKind};
use beatseam_core::offline::{BackendError, DownloadError, DownloadRequest, Downloaded, OfflineBackend};

/// Not `Copy`, so the host clones it like the native one.
#[derive(Clone, Default)]
pub struct NoFiles;

fn unsupported() -> FileAccessError {
    FileAccessError::Unsupported("Local folders aren't supported in this web app yet".into())
}

impl FileAccess for NoFiles {
    async fn request_root(&self, _kind: RootKind) -> Result<Option<GrantedRoot>, FileAccessError> {
        Err(unsupported())
    }
    async fn list_granted_roots(&self) -> Result<Vec<GrantedRoot>, FileAccessError> {
        Ok(Vec::new())
    }
    async fn revoke_root(&self, _root_id: &str) -> Result<(), FileAccessError> {
        Ok(())
    }
    async fn list_directory(&self, _root_id: &str, _path: Option<&str>, _opts: CallOptions) -> Result<Vec<DirectoryEntry>, FileAccessError> {
        Ok(Vec::new())
    }
    async fn read_file_bytes(&self, _file: &FileRef, _opts: CallOptions) -> Result<Vec<u8>, FileAccessError> {
        Err(unsupported())
    }
    async fn read_file_text(&self, _file: &FileRef, _opts: CallOptions) -> Result<String, FileAccessError> {
        Err(unsupported())
    }
    async fn write_file_text(&self, _root_id: &str, _path: &str, _contents: &str) -> Result<(), FileAccessError> {
        Err(unsupported())
    }
}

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
