//! Persisted library roots: the folders the person granted on a previous run, re-registered with
//! [`StdFileAccess`] at startup (that type keeps its roots in memory only) and saved back whenever they change.

use std::path::{Path, PathBuf};

use beatseam_core::file_access::{GrantedRoot, RootKind};
use beatseam_native::StdFileAccess;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PersistedRoot {
    /// The granted id `StdFileAccess` derives from the path; stored so removal needs no disk probing.
    id: String,
    path: PathBuf,
    /// `"library"` or `"lyrics"` (`RootKind` itself has no serde impl).
    kind: String,
}

fn kind_str(kind: &RootKind) -> String {
    match kind {
        RootKind::Library => "library".to_owned(),
        RootKind::Lyrics => "lyrics".to_owned(),
    }
}

fn kind_parse(s: &str) -> RootKind {
    if s == "lyrics" { RootKind::Lyrics } else { RootKind::Library }
}

/// The granted folders, mirrored to `roots.json` next to the library database.
#[derive(Clone, Debug, Default)]
pub struct PersistentRoots {
    file: Option<PathBuf>,
    roots: Vec<PersistedRoot>,
}

impl PersistentRoots {
    /// Loads the persisted list from `file` (a missing or unreadable file just means "no folders yet").
    pub fn load(file: &Path) -> Self {
        let roots = std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self { file: Some(file.to_owned()), roots }
    }

    /// Registers every persisted folder with `files`, returning the granted roots that still exist on disk.
    pub fn apply(&self, files: &StdFileAccess) -> Vec<GrantedRoot> {
        self.roots
            .iter()
            .filter_map(|root| files.add_root(&root.path, None, kind_parse(&root.kind)).ok())
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// The persisted `(granted id, folder)` pairs, for resolving a picked file back to its root.
    pub fn entries(&self) -> Vec<(String, PathBuf)> {
        self.roots.iter().map(|r| (r.id.clone(), r.path.clone())).collect()
    }

    /// Adds (or finds) a folder and persists the list. Returns the granted root.
    pub fn add(&mut self, files: &StdFileAccess, path: &Path, kind: RootKind) -> Result<GrantedRoot, String> {
        let granted = files.add_root(path, None, kind).map_err(|e| e.to_string())?;
        if !self.roots.iter().any(|r| r.id == granted.id) {
            let clean = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
            let clean = PathBuf::from(clean.to_string_lossy().trim_start_matches(r"\\?\").to_owned());
            self.roots.push(PersistedRoot { id: granted.id.clone(), path: clean, kind: kind_str(&kind) });
            self.save();
        }
        Ok(granted)
    }

    /// Forgets a folder by granted id and persists the list. (Revoking it from the in-memory
    /// [`StdFileAccess`] is the caller's async job.)
    pub fn remove(&mut self, root_id: &str) {
        self.roots.retain(|r| r.id != root_id);
        self.save();
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&self.roots) {
            let _ = std::fs::write(file, text);
        }
    }
}
