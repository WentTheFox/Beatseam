//! A file-backed [`SecretStore`] for the server device token, inside the per-user data directory. On Windows the file
//! is encrypted with DPAPI for the signed-in user; elsewhere it relies on the file's own permissions (the Keychain
//! and Secret Service can replace this without changing callers).

use std::path::PathBuf;

use beatseam_server_mode::SecretStore;

pub struct FileSecretStore {
    file: PathBuf,
}

impl FileSecretStore {
    pub fn new(file: PathBuf) -> Self {
        Self { file }
    }

    fn write(&self, token: &str) {
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // A token that can't be protected isn't written at all: signing in again beats leaving it readable.
        match seal(token) {
            Some(bytes) => {
                let _ = std::fs::write(&self.file, bytes);
            }
            None => eprintln!("couldn't encrypt the sign-in token; it won't be remembered"),
        }
    }
}

impl SecretStore for FileSecretStore {
    async fn get(&self) -> Option<String> {
        let bytes = std::fs::read(&self.file).ok()?;
        let (token, was_plain) = unseal(&bytes)?;
        if was_plain {
            self.write(&token);
        }
        Some(token)
    }

    async fn set(&self, value: Option<&str>) {
        match value {
            Some(token) => self.write(token),
            None => {
                let _ = std::fs::remove_file(&self.file);
            }
        }
    }
}

fn plain(bytes: &[u8]) -> Option<String> {
    let trimmed = std::str::from_utf8(bytes).ok()?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(not(windows))]
fn seal(token: &str) -> Option<Vec<u8>> {
    Some(token.as_bytes().to_vec())
}

#[cfg(not(windows))]
fn unseal(bytes: &[u8]) -> Option<(String, bool)> {
    plain(bytes).map(|token| (token, false))
}

/// Marks an encrypted file; one without it was written by an earlier build in the clear.
#[cfg(windows)]
const SEALED: &[u8] = b"DPAPI1\n";

#[cfg(windows)]
fn seal(token: &str) -> Option<Vec<u8>> {
    let sealed = dpapi::protect(token.as_bytes())?;
    Some([SEALED, &sealed].concat())
}

/// The token, and whether it was stored in the clear.
#[cfg(windows)]
fn unseal(bytes: &[u8]) -> Option<(String, bool)> {
    match bytes.strip_prefix(SEALED) {
        Some(sealed) => plain(&dpapi::unprotect(sealed)?).map(|token| (token, false)),
        None => plain(bytes).map(|token| (token, true)),
    }
}

#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        call(data, |input, output| {
            // SAFETY: `input` points at `data` for the length it states, and every optional argument is null.
            unsafe { CryptProtectData(input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, output) }
        })
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        call(data, |input, output| {
            // SAFETY: as in `protect`.
            unsafe { CryptUnprotectData(input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, output) }
        })
    }

    fn call(data: &[u8], f: impl FnOnce(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> i32) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(data.len()).ok()?, pbData: data.as_ptr().cast_mut() };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        if f(&input, &mut output) == 0 || output.pbData.is_null() {
            return None;
        }
        // SAFETY: a successful call returns `cbData` bytes allocated with `LocalAlloc`, which are copied and freed here.
        unsafe {
            let copy = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            Some(copy)
        }
    }
}

#[cfg(test)]
mod tests {
    use beatseam_core::http::block_on;

    use super::*;

    fn store(name: &str) -> FileSecretStore {
        let file = std::env::temp_dir().join(format!("beatseam-secret-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        FileSecretStore::new(file)
    }

    #[test]
    fn a_token_round_trips_and_can_be_forgotten() {
        let store = store("round-trip");
        block_on(store.set(Some("token-123")));
        assert_eq!(block_on(store.get()).as_deref(), Some("token-123"));
        #[cfg(windows)]
        assert!(!std::fs::read(&store.file).unwrap().windows(9).any(|w| w == b"token-123"));
        block_on(store.set(None));
        assert_eq!(block_on(store.get()), None);
    }

    #[test]
    fn a_token_left_in_the_clear_is_still_read_and_then_protected() {
        let store = store("plain");
        std::fs::write(&store.file, "old-token\n").unwrap();
        assert_eq!(block_on(store.get()).as_deref(), Some("old-token"));
        #[cfg(windows)]
        assert!(std::fs::read(&store.file).unwrap().starts_with(SEALED));
        assert_eq!(block_on(store.get()).as_deref(), Some("old-token"));
        block_on(store.set(None));
    }
}
