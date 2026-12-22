use std::path::{Component, Path, PathBuf};

use beatseam_core::file_access::{CallOptions, DirectoryEntry, EntryKind, FileAccess, FileAccessError, FileRef, GrantedRoot, RootKind};
use sha2::{Digest as _, Sha256};
use tokio::io::AsyncReadExt as _;

/// File access over the server's disk. Roots are the top-level directories under `base_dir`;
/// `lyrics_root_ids` marks those that hold only `.lrc` files.
pub struct ServerFileAccess {
    pub base_dir: PathBuf,
    pub lyrics_root_ids: Vec<String>,
}

impl ServerFileAccess {
    pub fn new(base_dir: impl Into<PathBuf>, lyrics_root_ids: Vec<String>) -> Self {
        Self {
            base_dir: base_dir.into(),
            lyrics_root_ids,
        }
    }

    pub fn is_lyrics_root(&self, id: &str) -> bool {
        self.lyrics_root_ids.iter().any(|candidate| candidate == id)
    }

    pub async fn discover_roots(&self) -> Result<Vec<GrantedRoot>, FileAccessError> {
        let mut entries = match tokio::fs::read_dir(&self.base_dir).await {
            Ok(entries) => entries,
            Err(_) => return Ok(Vec::new()),
        };
        let mut roots = Vec::new();
        while let Some(entry) = entries.next_entry().await.map_err(|error| FileAccessError::Io(error.to_string()))? {
            let file_type = match entry.file_type().await {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if !file_type.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = if self.is_lyrics_root(&name) { RootKind::Lyrics } else { RootKind::Library };
            roots.push(GrantedRoot {
                display_name: name.clone(),
                id: name,
                kind,
                removable: false,
            });
        }
        roots.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(roots)
    }

    async fn root_absolute_path(&self, root_id: &str) -> Result<PathBuf, FileAccessError> {
        let root = self
            .discover_roots()
            .await?
            .into_iter()
            .find(|root| root.id == root_id)
            .ok_or_else(|| FileAccessError::UnknownRoot(root_id.to_owned()))?;
        Ok(self.base_dir.join(root.display_name))
    }

    /// Resolves `relative_path` under `root_id` and verifies, after following symlinks, that it stays inside the root.
    pub async fn resolve_safe_path(&self, root_id: &str, relative_path: Option<&str>) -> Result<PathBuf, FileAccessError> {
        let root_path = self.root_absolute_path(root_id).await?;
        let joined = root_path.join(relative_path.unwrap_or(""));
        let real_root = tokio::fs::canonicalize(&root_path)
            .await
            .map_err(|error| map_io_error(error, relative_path))?;
        let real_joined = match tokio::fs::canonicalize(&joined).await {
            Ok(path) => path,
            Err(error) => return Err(map_resolve_error(error, relative_path)),
        };
        if real_joined != real_root && !real_joined.starts_with(&real_root) {
            return Err(FileAccessError::Io(format!(
                "Path \"{}\" escapes its root",
                relative_path.unwrap_or("")
            )));
        }
        Ok(real_joined)
    }

    pub async fn resolve_safe_write_path(&self, root_id: &str, relative_path: &str) -> Result<PathBuf, FileAccessError> {
        let mut parts = relative_path.split('/');
        let file_name = parts.next_back().unwrap_or_default();
        if file_name.is_empty() || file_name == "." || file_name == ".." {
            return Err(FileAccessError::Io(format!("Invalid file name in \"{relative_path}\"")));
        }
        let parent = parts.collect::<Vec<_>>().join("/");
        let parent_dir = if parent.is_empty() {
            self.resolve_safe_path(root_id, None).await?
        } else {
            self.resolve_safe_path(root_id, Some(&parent)).await?
        };
        Ok(parent_dir.join(file_name))
    }

    pub async fn absolute_path_of(&self, file: &FileRef) -> Result<PathBuf, FileAccessError> {
        let suffix = format!(":{}", file.relative_path);
        let root_id = file
            .id
            .strip_suffix(&suffix)
            .ok_or_else(|| FileAccessError::NotFound(file.id.clone()))?;
        self.resolve_safe_path(root_id, Some(&file.relative_path)).await
    }

    /// A FileRef for a path under a root, for reading the file when only the track record is known.
    pub fn file_ref(&self, root_id: &str, relative_path: &str, size_bytes: u64, last_modified_ms: f64) -> FileRef {
        FileRef {
            id: format!("{root_id}:{relative_path}"),
            name: relative_path.rsplit('/').next().unwrap_or(relative_path).to_owned(),
            relative_path: relative_path.to_owned(),
            size_bytes,
            last_modified_ms,
        }
    }
}

fn map_io_error(error: std::io::Error, relative_path: Option<&str>) -> FileAccessError {
    map_resolve_error(error, relative_path)
}

fn map_resolve_error(error: std::io::Error, relative_path: Option<&str>) -> FileAccessError {
    if error.kind() == std::io::ErrorKind::NotFound {
        FileAccessError::NotFound(format!("Path \"{}\" not found", relative_path.unwrap_or("")))
    } else {
        FileAccessError::Io(error.to_string())
    }
}

impl FileAccess for ServerFileAccess {
    async fn request_root(&self, _kind: RootKind) -> Result<Option<GrantedRoot>, FileAccessError> {
        Err(FileAccessError::Unsupported(
            "Server roots are defined by volume mounts, not requested".into(),
        ))
    }

    async fn list_granted_roots(&self) -> Result<Vec<GrantedRoot>, FileAccessError> {
        self.discover_roots().await
    }

    async fn revoke_root(&self, _root_id: &str) -> Result<(), FileAccessError> {
        Err(FileAccessError::Unsupported(
            "Server roots are defined by volume mounts, not revoked".into(),
        ))
    }

    async fn list_directory(&self, root_id: &str, relative_path: Option<&str>, _opts: CallOptions) -> Result<Vec<DirectoryEntry>, FileAccessError> {
        let dir_path = self.resolve_safe_path(root_id, relative_path).await?;
        let prefix = relative_path.filter(|p| !p.is_empty()).map(|p| format!("{p}/")).unwrap_or_default();
        let mut children = tokio::fs::read_dir(&dir_path)
            .await
            .map_err(|error| map_io_error(error, relative_path))?;
        let mut entries = Vec::new();
        while let Some(child) = children.next_entry().await.map_err(|error| FileAccessError::Io(error.to_string()))? {
            let name = child.file_name().to_string_lossy().into_owned();
            let child_relative_path = format!("{prefix}{name}");
            let file_type = match child.file_type().await {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                entries.push(DirectoryEntry {
                    name,
                    relative_path: child_relative_path,
                    kind: EntryKind::Directory,
                });
            } else if file_type.is_file() {
                let metadata = tokio::fs::metadata(child.path())
                    .await
                    .map_err(|error| FileAccessError::Io(error.to_string()))?;
                let size_bytes = metadata.len();
                let last_modified_ms = metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_millis() as f64)
                    .unwrap_or(0.0);
                let file = FileRef {
                    id: format!("{root_id}:{child_relative_path}"),
                    name: name.clone(),
                    relative_path: child_relative_path.clone(),
                    size_bytes,
                    last_modified_ms,
                };
                entries.push(DirectoryEntry {
                    name,
                    relative_path: child_relative_path,
                    kind: EntryKind::File(file),
                });
            }
        }
        Ok(entries)
    }

    async fn read_file_bytes(&self, file: &FileRef, _opts: CallOptions) -> Result<Vec<u8>, FileAccessError> {
        let path = self.absolute_path_of(file).await?;
        tokio::fs::read(path).await.map_err(|error| map_io_error(error, Some(&file.relative_path)))
    }

    async fn read_file_text(&self, file: &FileRef, _opts: CallOptions) -> Result<String, FileAccessError> {
        let bytes = self.read_file_bytes(file, CallOptions::default()).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    async fn write_file_text(&self, root_id: &str, relative_path: &str, contents: &str) -> Result<(), FileAccessError> {
        let target = self.resolve_safe_write_path(root_id, relative_path).await?;
        tokio::fs::write(target, contents.as_bytes())
            .await
            .map_err(|error| {
                if matches!(error.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) {
                    FileAccessError::Io("read-only".to_owned())
                } else {
                    FileAccessError::Io(error.to_string())
                }
            })
    }

    async fn content_hash(&self, file: &FileRef) -> Result<Option<String>, FileAccessError> {
        let path = self.absolute_path_of(file).await?;
        let mut handle = tokio::fs::File::open(path).await.map_err(|error| map_io_error(error, Some(&file.relative_path)))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = handle.read(&mut buffer).await.map_err(|error| FileAccessError::Io(error.to_string()))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Some(hex))
    }
}

/// True when `path` is a plain relative path that can't escape by itself (kept for the HTTP file route).
pub fn is_safe_relative_path(path: &str) -> bool {
    !path.contains('\0') && Path::new(path).components().all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}
