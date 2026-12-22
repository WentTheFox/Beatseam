//! [`StdFileAccess`] behind an `Arc`, so the same in-memory roots can be shared between the persistent-roots
//! bookkeeping (which calls the inherent `add_root`) and the `FileAccess` adapters that take it by value
//! (the mode-aware local/server file access).

use std::sync::Arc;

use beatseam_core::audio::MediaBytes;
use beatseam_core::file_access::{
    CallOptions, DirectoryEntry, FileAccess, FileAccessError, FileRef, GrantedRoot, LyricsAnswer, RootKind,
};
use beatseam_native::StdFileAccess;

#[derive(Clone)]
pub struct SharedStdFileAccess(pub Arc<StdFileAccess>);

impl FileAccess for SharedStdFileAccess {
    async fn request_root(&self, kind: RootKind) -> Result<Option<GrantedRoot>, FileAccessError> {
        self.0.request_root(kind).await
    }

    async fn list_granted_roots(&self) -> Result<Vec<GrantedRoot>, FileAccessError> {
        self.0.list_granted_roots().await
    }

    async fn revoke_root(&self, root_id: &str) -> Result<(), FileAccessError> {
        self.0.revoke_root(root_id).await
    }

    async fn list_directory(
        &self,
        root_id: &str,
        relative_path: Option<&str>,
        opts: CallOptions,
    ) -> Result<Vec<DirectoryEntry>, FileAccessError> {
        self.0.list_directory(root_id, relative_path, opts).await
    }

    async fn read_file_bytes(&self, file: &FileRef, opts: CallOptions) -> Result<Vec<u8>, FileAccessError> {
        self.0.read_file_bytes(file, opts).await
    }

    async fn open_media(&self, file: &FileRef) -> Option<Box<dyn MediaBytes>> {
        self.0.open_media(file).await
    }

    async fn read_file_text(&self, file: &FileRef, opts: CallOptions) -> Result<String, FileAccessError> {
        self.0.read_file_text(file, opts).await
    }

    async fn write_file_text(&self, root_id: &str, relative_path: &str, contents: &str) -> Result<(), FileAccessError> {
        self.0.write_file_text(root_id, relative_path, contents).await
    }

    async fn load_lyrics(&self, track_file_id: &str) -> Result<LyricsAnswer, FileAccessError> {
        self.0.load_lyrics(track_file_id).await
    }

    async fn content_hash(&self, file: &FileRef) -> Result<Option<String>, FileAccessError> {
        self.0.content_hash(file).await
    }
}
