//! A file-backed [`SecretStore`] for the server device token: a plain file inside the per-user data directory
//! (its permissions are the user's own on every supported OS). The platform-native stores (DPAPI on Windows,
//! Keychain on macOS, Secret Service on Linux) can replace this without changing callers.

use std::path::PathBuf;

use beatseam_server_mode::SecretStore;

pub struct FileSecretStore {
    file: PathBuf,
}

impl FileSecretStore {
    pub fn new(file: PathBuf) -> Self {
        Self { file }
    }
}

impl SecretStore for FileSecretStore {
    async fn get(&self) -> Option<String> {
        let text = std::fs::read_to_string(&self.file).ok()?;
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    async fn set(&self, value: Option<&str>) {
        match value {
            Some(token) => {
                if let Some(dir) = self.file.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(&self.file, token);
            }
            None => {
                let _ = std::fs::remove_file(&self.file);
            }
        }
    }
}
