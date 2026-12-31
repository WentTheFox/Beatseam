//! Server tracks that are already on this device: a file in one of the person's own folders that is byte for byte the
//! server's. Those play from that file, with nothing to download.
//!
//! Only files whose size matches a server track are hashed, and a hash is remembered for as long as the file's size
//! and modification time stay what they were.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use crate::file_access::{FileAccess, FileRef};
use crate::library_scan::walk_directory;
use crate::library_store::{LibraryStore, StoreError};

const KEY: &str = "offline.localMatches";
/// Hashing a library takes minutes: what has been worked out is kept this often, in case the app is closed midway.
const SAVE_EVERY: usize = 25;

#[derive(Clone, Debug, PartialEq)]
struct Hashed {
    size_bytes: u64,
    last_modified_ms: f64,
    sha256: String,
}

#[derive(Default)]
struct State {
    /// Server track id to the local file that is the same.
    matches: HashMap<String, FileRef>,
    /// Local file id to what it hashed to.
    hashes: HashMap<String, Hashed>,
    refreshing: bool,
}

#[derive(Default)]
pub struct LocalMatches {
    state: Mutex<State>,
}

impl LocalMatches {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The local file to use for a server track, if there is one.
    pub fn get(&self, server_file_id: &str) -> Option<FileRef> {
        self.state().matches.get(server_file_id).cloned()
    }

    pub fn contains(&self, server_file_id: &str) -> bool {
        self.state().matches.contains_key(server_file_id)
    }

    /// Restores what the last refresh found, so it holds from the start.
    pub async fn load<S: LibraryStore>(&self, store: &S) {
        let Ok(Some(raw)) = store.get_setting(KEY).await else { return };
        let Ok(value) = serde_json::from_str::<Value>(&raw) else { return };
        let text = |v: &Value| v.as_str().map(str::to_owned);
        let mut state = self.state();
        for (id, m) in value["matches"].as_object().into_iter().flatten() {
            let file = || {
                Some(FileRef {
                    id: text(&m["id"])?,
                    name: text(&m["name"])?,
                    relative_path: text(&m["path"])?,
                    size_bytes: m["size"].as_u64()?,
                    last_modified_ms: m["modified"].as_f64()?,
                })
            };
            if let Some(file) = file() {
                state.matches.insert(id.clone(), file);
            }
        }
        for (id, h) in value["hashes"].as_object().into_iter().flatten() {
            let hashed = || Some(Hashed { size_bytes: h["size"].as_u64()?, last_modified_ms: h["modified"].as_f64()?, sha256: text(&h["sha256"])? });
            if let Some(hashed) = hashed() {
                state.hashes.insert(id.clone(), hashed);
            }
        }
    }

    async fn save<S: LibraryStore>(&self, store: &S) -> Result<(), StoreError> {
        let raw = {
            let state = self.state();
            let matches: BTreeMap<_, _> = state
                .matches
                .iter()
                .map(|(id, f)| (id, json!({"id": f.id, "name": f.name, "path": f.relative_path, "size": f.size_bytes, "modified": f.last_modified_ms})))
                .collect();
            let hashes: BTreeMap<_, _> =
                state.hashes.iter().map(|(id, h)| (id, json!({"size": h.size_bytes, "modified": h.last_modified_ms, "sha256": h.sha256}))).collect();
            json!({"matches": matches, "hashes": hashes}).to_string()
        };
        store.put_setting(KEY, &raw).await
    }

    /// Looks through the folders in `local` for the tracks of the server's roots. `hash` gives a file's SHA-256 as hex.
    /// Returns the server tracks that gained or lost a local copy; a call made while one is running does nothing.
    pub async fn refresh<S, F, H, Fut>(&self, store: &S, local: &F, server_root_ids: &[String], hash: H) -> Result<Vec<String>, StoreError>
    where
        S: LibraryStore,
        F: FileAccess,
        H: Fn(FileRef) -> Fut,
        Fut: Future<Output = Option<String>>,
    {
        if std::mem::replace(&mut self.state().refreshing, true) {
            return Ok(Vec::new());
        }
        let result = self.look(store, local, server_root_ids, hash).await;
        self.state().refreshing = false;
        result
    }

    async fn look<S, F, H, Fut>(&self, store: &S, local: &F, server_root_ids: &[String], hash: H) -> Result<Vec<String>, StoreError>
    where
        S: LibraryStore,
        F: FileAccess,
        H: Fn(FileRef) -> Fut,
        Fut: Future<Output = Option<String>>,
    {
        // Size to the server tracks of that size, with their hashes.
        let mut wanted: HashMap<u64, Vec<(String, String)>> = HashMap::new();
        for track in store.list_all_tracks().await? {
            if track.missing || !server_root_ids.contains(&track.root_id) {
                continue;
            }
            if let Some(sha256) = store.get_metadata(&track.file_id).await?.and_then(|m| m.content_hash) {
                wanted.entry(track.size_bytes).or_default().push((track.file_id, sha256));
            }
        }

        let before: HashSet<String> = self.state().matches.keys().cloned().collect();
        let mut unsaved = 0;
        let mut found: HashMap<String, FileRef> = HashMap::new();
        let mut seen: HashSet<String> = HashSet::new();
        if !wanted.is_empty() {
            for root in local.list_granted_roots().await.unwrap_or_default() {
                let Ok(walk) = walk_directory(local, &root.id, None, None, None).await else { continue };
                for file in walk.files {
                    let Some(tracks) = wanted.get(&file.size_bytes) else { continue };
                    let known = self
                        .state()
                        .hashes
                        .get(&file.id)
                        .filter(|h| h.size_bytes == file.size_bytes && h.last_modified_ms == file.last_modified_ms)
                        .map(|h| h.sha256.clone());
                    let sha256 = match known {
                        Some(sha256) => sha256,
                        None => {
                            let Some(sha256) = hash(file.clone()).await else { continue };
                            self.state().hashes.insert(
                                file.id.clone(),
                                Hashed { size_bytes: file.size_bytes, last_modified_ms: file.last_modified_ms, sha256: sha256.clone() },
                            );
                            unsaved += 1;
                            sha256
                        }
                    };
                    seen.insert(file.id.clone());
                    for (server_id, _) in tracks.iter().filter(|(_, expected)| expected.eq_ignore_ascii_case(&sha256)) {
                        found.insert(server_id.clone(), file.clone());
                        // Usable straight away, not only once everything has been looked at.
                        self.state().matches.insert(server_id.clone(), file.clone());
                    }
                    if unsaved >= SAVE_EVERY {
                        unsaved = 0;
                        self.save(store).await?;
                    }
                }
            }
        }

        let changed = {
            let mut state = self.state();
            let changed: Vec<String> =
                found.keys().filter(|id| !before.contains(*id)).chain(before.iter().filter(|id| !found.contains_key(*id))).cloned().collect();
            state.matches = found;
            state.hashes.retain(|id, _| seen.contains(id));
            changed
        };
        self.save(store).await?;
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::file_access::{GrantedRoot, MemoryFileAccess, RootKind};
    use crate::http::block_on;
    use crate::library_store::{MemoryLibraryStore, TrackRecord};
    use crate::metadata::TrackMetadata;

    async fn server_track(store: &MemoryLibraryStore, id: &str, content: &str) {
        let size_bytes = content.len() as u64;
        store
            .upsert_track(TrackRecord {
                file_id: id.into(),
                root_id: "server".into(),
                relative_path: id.into(),
                size_bytes,
                last_modified_ms: 0.0,
                missing: false,
            })
            .await
            .unwrap();
        // The "hash" of a file in these tests is its content.
        store
            .put_metadata(TrackMetadata {
                file_id: id.into(),
                title: None,
                artists: Vec::new(),
                album: None,
                duration_seconds: None,
                size_bytes,
                last_modified_ms: 0.0,
                parser_version: 1,
                content_hash: Some(content.into()),
            })
            .await
            .unwrap();
    }

    #[test]
    fn files_that_are_the_same_are_matched_and_only_likely_ones_are_hashed_once() {
        block_on(async {
            let store = MemoryLibraryStore::new();
            server_track(&store, "s:same", "abcdef").await;
            server_track(&store, "s:retagged", "123456789").await;
            let files = MemoryFileAccess::new([("music/a.mp3", "abcdef"), ("music/b.mp3", "12345678X"), ("music/c.mp3", "no track is this long")])
                .with_roots([GrantedRoot { id: "root".into(), display_name: "music".into(), kind: RootKind::Library, removable: true }]);
            let hashed = RefCell::new(Vec::new());
            let hash = |file: FileRef| {
                hashed.borrow_mut().push(file.name.clone());
                let files = &files;
                async move { files.read_file_text(&file, Default::default()).await.ok() }
            };
            let roots = ["server".to_owned()];

            let matches = LocalMatches::default();
            let changed = matches.refresh(&store, &files, &roots, hash).await.unwrap();
            assert_eq!(changed, ["s:same"]);
            assert_eq!(matches.get("s:same").unwrap().name, "a.mp3");
            assert!(!matches.contains("s:retagged"));
            hashed.borrow_mut().sort();
            assert_eq!(*hashed.borrow(), ["a.mp3", "b.mp3"]);

            // The next start knows without looking, and looking again hashes nothing.
            let again = LocalMatches::default();
            again.load(&store).await;
            assert_eq!(again.get("s:same"), matches.get("s:same"));
            hashed.borrow_mut().clear();
            assert!(again.refresh(&store, &files, &roots, hash).await.unwrap().is_empty());
            assert!(hashed.borrow().is_empty());

            // A file that is gone is no longer a copy.
            files.remove_file("music/a.mp3");
            assert_eq!(again.refresh(&store, &files, &roots, hash).await.unwrap(), ["s:same"]);
            assert!(!again.contains("s:same"));
        });
    }
}
