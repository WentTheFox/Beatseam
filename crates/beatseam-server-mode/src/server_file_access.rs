use std::future::Future;

use beatseam_core::audio::MediaBytes;
use beatseam_core::file_access::{CallOptions, DirectoryEntry, FileAccess, FileAccessError, FileRef, GrantedRoot, LyricsAnswer, RootKind};
use beatseam_core::library_store::LibraryStore;
use beatseam_core::offline::{BackendError, OfflineBackend, OfflineLibrary, OfflineRuntime, OfflineSource};

/// An operation that only makes sense with local folders (granting a folder, editing an .m3u8 in place, ...).
pub fn unsupported(what: &str) -> FileAccessError {
    FileAccessError::Unsupported(format!("{what} isn't available while the library comes from a server"))
}

/// What file access needs of the server connection.
pub trait ServerLink {
    /// Whether the library currently comes from a server (decided per call, so signing in or out takes effect at once).
    fn is_active(&self) -> bool;
    /// The roots named by the last sync (no network).
    fn roots(&self) -> Vec<GrantedRoot>;
    /// A track's audio from the server; fails when there is no connection.
    fn stream_bytes(&self, file_id: &str) -> impl Future<Output = Result<Vec<u8>, FileAccessError>>;
    /// The same audio, read as it is needed.
    fn open_stream(&self, _file_id: &str) -> Option<Box<dyn MediaBytes>> {
        None
    }
    /// The server's parsed lyrics for a track.
    fn lyrics_for(&self, track_file_id: &str) -> impl Future<Output = Result<LyricsAnswer, FileAccessError>>;
}

/// Downloaded copies, as file access uses them.
pub trait OfflineAccess {
    /// A downloaded (and still current) copy's bytes, if there is one.
    fn read(&self, file_id: &str) -> impl Future<Output = Result<Option<Vec<u8>>, BackendError>>;
    /// Keeping what is played: one transfer to storage serves both the play and the copy. `true` when a copy is stored.
    fn fetch_for_playback(&self, file_id: &str) -> impl Future<Output = bool>;
}

/// No offline storage on this platform.
pub struct NoOffline;

impl OfflineAccess for NoOffline {
    async fn read(&self, _file_id: &str) -> Result<Option<Vec<u8>>, BackendError> {
        Ok(None)
    }
    async fn fetch_for_playback(&self, _file_id: &str) -> bool {
        false
    }
}

impl<B, S, V, R> OfflineAccess for OfflineLibrary<B, S, V, R>
where
    B: OfflineBackend + 'static,
    S: LibraryStore + 'static,
    V: OfflineSource + 'static,
    R: OfflineRuntime + 'static,
{
    async fn read(&self, file_id: &str) -> Result<Option<Vec<u8>>, BackendError> {
        OfflineLibrary::read(self, file_id).await
    }
    async fn fetch_for_playback(&self, file_id: &str) -> bool {
        OfflineLibrary::fetch_for_playback(self, file_id).await
    }
}

/// File access over the server's library. The library itself arrives through the sync, so this only has to name the roots
/// (from the last sync, no network) and hand over a track's audio on request.
pub struct ServerFileAccess<V, O> {
    link: V,
    offline: O,
}

impl<V: ServerLink, O: OfflineAccess> ServerFileAccess<V, O> {
    pub fn new(link: V, offline: O) -> Self {
        Self { link, offline }
    }
}

impl<V: ServerLink, O: OfflineAccess> FileAccess for ServerFileAccess<V, O> {
    async fn request_root(&self, _kind: RootKind) -> Result<Option<GrantedRoot>, FileAccessError> {
        Err(unsupported("Adding a folder"))
    }

    async fn list_granted_roots(&self) -> Result<Vec<GrantedRoot>, FileAccessError> {
        Ok(self.link.roots())
    }

    async fn revoke_root(&self, _root_id: &str) -> Result<(), FileAccessError> {
        Err(unsupported("Removing a folder"))
    }

    async fn list_directory(&self, _root_id: &str, _relative_path: Option<&str>, _opts: CallOptions) -> Result<Vec<DirectoryEntry>, FileAccessError> {
        Ok(Vec::new())
    }

    async fn open_media(&self, file: &FileRef) -> Option<Box<dyn MediaBytes>> {
        // Same order as below: a stored copy, then one stored while playing, then the server.
        if let Ok(Some(stored)) = self.offline.read(&file.id).await {
            return Some(Box::new(std::io::Cursor::new(stored)));
        }
        if self.offline.fetch_for_playback(&file.id).await
            && let Ok(Some(kept)) = self.offline.read(&file.id).await
        {
            return Some(Box::new(std::io::Cursor::new(kept)));
        }
        self.link.open_stream(&file.id)
    }

    async fn read_file_bytes(&self, file: &FileRef, _opts: CallOptions) -> Result<Vec<u8>, FileAccessError> {
        // A downloaded (and still current) copy plays with no network at all.
        if let Some(stored) = self.offline.read(&file.id).await.map_err(|e| FileAccessError::Io(e.0))? {
            return Ok(stored);
        }
        if self.offline.fetch_for_playback(&file.id).await
            && let Some(kept) = self.offline.read(&file.id).await.map_err(|e| FileAccessError::Io(e.0))?
        {
            return Ok(kept);
        }
        self.link.stream_bytes(&file.id).await
    }

    async fn read_file_text(&self, _file: &FileRef, _opts: CallOptions) -> Result<String, FileAccessError> {
        Err(unsupported("Reading lyrics files"))
    }

    async fn write_file_text(&self, _root_id: &str, _relative_path: &str, _contents: &str) -> Result<(), FileAccessError> {
        Err(unsupported("Editing playlist files"))
    }

    async fn load_lyrics(&self, track_file_id: &str) -> Result<LyricsAnswer, FileAccessError> {
        self.link.lyrics_for(track_file_id).await
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use beatseam_core::http::block_on;

    use super::*;

    #[derive(Clone)]
    struct Link {
        active: Rc<Cell<bool>>,
        streamed: Rc<RefCell<Vec<String>>>,
    }

    impl ServerLink for Link {
        fn is_active(&self) -> bool {
            self.active.get()
        }
        fn roots(&self) -> Vec<GrantedRoot> {
            vec![GrantedRoot { id: "server-root".into(), display_name: "Server".into(), kind: RootKind::Library, removable: false }]
        }
        async fn stream_bytes(&self, file_id: &str) -> Result<Vec<u8>, FileAccessError> {
            self.streamed.borrow_mut().push(file_id.to_owned());
            Ok(b"streamed".to_vec())
        }
        async fn lyrics_for(&self, _id: &str) -> Result<LyricsAnswer, FileAccessError> {
            Ok(LyricsAnswer::NoLyrics)
        }
    }

    struct Stored {
        has: Cell<bool>,
        keep_on_play: Cell<bool>,
    }

    impl OfflineAccess for Rc<Stored> {
        async fn read(&self, _id: &str) -> Result<Option<Vec<u8>>, BackendError> {
            Ok(self.has.get().then(|| b"stored".to_vec()))
        }
        async fn fetch_for_playback(&self, _id: &str) -> bool {
            if self.keep_on_play.get() {
                self.has.set(true);
            }
            self.keep_on_play.get()
        }
    }

    fn file() -> FileRef {
        FileRef { id: "a".into(), name: "a.mp3".into(), relative_path: "a.mp3".into(), size_bytes: 1, last_modified_ms: 1.0 }
    }

    fn setup(has: bool, keep: bool) -> (ServerFileAccess<Link, Rc<Stored>>, Link) {
        let link = Link { active: Rc::new(Cell::new(true)), streamed: Rc::default() };
        let stored = Rc::new(Stored { has: Cell::new(has), keep_on_play: Cell::new(keep) });
        (ServerFileAccess::new(link.clone(), stored), link)
    }

    fn bytes(fa: &impl FileAccess) -> Vec<u8> {
        block_on(fa.read_file_bytes(&file(), CallOptions::default())).unwrap()
    }

    #[test]
    fn a_downloaded_copy_wins_then_a_kept_play_then_the_stream() {
        let (fa, link) = setup(true, false);
        assert_eq!(bytes(&fa), b"stored");
        assert!(link.streamed.borrow().is_empty());

        let (fa, link) = setup(false, true);
        assert_eq!(bytes(&fa), b"stored", "the play fetch stored it, so it is read from storage");
        assert!(link.streamed.borrow().is_empty());

        let (fa, link) = setup(false, false);
        assert_eq!(bytes(&fa), b"streamed");
        assert_eq!(*link.streamed.borrow(), ["a"]);
    }

    #[test]
    fn folder_operations_are_refused_with_a_message() {
        let (fa, _) = setup(false, false);
        assert_eq!(
            block_on(fa.request_root(RootKind::Library)).unwrap_err().to_string(),
            "Adding a folder isn't available while the library comes from a server"
        );
        assert_eq!(block_on(fa.revoke_root("x")).unwrap_err().to_string(), "Removing a folder isn't available while the library comes from a server");
        assert_eq!(
            block_on(fa.read_file_text(&file(), CallOptions::default())).unwrap_err().to_string(),
            "Reading lyrics files isn't available while the library comes from a server"
        );
        assert_eq!(
            block_on(fa.write_file_text("r", "p", "c")).unwrap_err().to_string(),
            "Editing playlist files isn't available while the library comes from a server"
        );
        assert_eq!(block_on(fa.list_directory("r", None, CallOptions::default())).unwrap(), vec![]);
    }
}
