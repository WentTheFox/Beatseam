//! Where the server device token is kept. A platform supplies a [`SecretBackend`]: a file in the per-user data
//! directory on desktop, the Android Keystore through the Kotlin side on Android.

use std::path::PathBuf;

use beatseam_server_mode::SecretStore;
use platform_desktop::FileSecretStore;

pub trait SecretBackend {
    fn get(&self) -> Option<String>;
    /// `None` forgets the token.
    fn set(&self, value: Option<&str>);
}

/// [`platform_desktop::FileSecretStore`] as a backend.
pub struct FileSecrets(FileSecretStore);

impl FileSecrets {
    pub fn new(file: PathBuf) -> Self {
        Self(FileSecretStore::new(file))
    }
}

impl SecretBackend for FileSecrets {
    fn get(&self) -> Option<String> {
        beatseam_core::http::block_on(self.0.get())
    }

    fn set(&self, value: Option<&str>) {
        beatseam_core::http::block_on(self.0.set(value))
    }
}

pub(crate) struct HostSecretStore(pub Box<dyn SecretBackend>);

impl SecretStore for HostSecretStore {
    async fn get(&self) -> Option<String> {
        self.0.get()
    }

    async fn set(&self, value: Option<&str>) {
        self.0.set(value)
    }
}
