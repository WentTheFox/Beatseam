use aes_gcm::aead::{Aead as _, KeyInit as _};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use rand::RngCore as _;
use rand::rngs::OsRng;
use sha2::Sha256;

use beatseam_api::encoding::{base64_url_decode, base64_url_encode};

const VERSION: &str = "v1";

/// Seals small secrets (TOTP seeds) so a copy of the database alone doesn't reveal them. AES-256-GCM, with the
/// `v1.<iv>.<tag>.<ciphertext>` base64url format the TS server writes.
pub struct SecretBox {
    key: [u8; 32],
}

impl SecretBox {
    /// `key_material` is any string or bytes of decent entropy; stretched to a 256-bit key with HKDF-SHA256.
    pub fn new(key_material: &str) -> Self {
        let hkdf = Hkdf::<Sha256>::new(Some(b"beatseam-secret-box"), key_material.as_bytes());
        let mut key = [0u8; 32];
        hkdf.expand(b"aes-256-gcm", &mut key).expect("32-byte key");
        Self { key }
    }

    pub fn seal(&self, plaintext: &str) -> String {
        let cipher = Aes256Gcm::new_from_slice(&self.key).expect("valid key");
        let mut iv = [0u8; 12];
        OsRng.fill_bytes(&mut iv);
        let encrypted = cipher
            .encrypt(Nonce::from_slice(&iv), plaintext.as_bytes())
            .expect("encryption succeeds");
        let (ciphertext, tag) = encrypted.split_at(encrypted.len() - 16);
        format!(
            "{VERSION}.{}.{}.{}",
            base64_url_encode(&iv),
            base64_url_encode(tag),
            base64_url_encode(ciphertext)
        )
    }

    pub fn open(&self, sealed: &str) -> Result<String, String> {
        let parts: Vec<&str> = sealed.split('.').collect();
        let [version, iv, tag, ciphertext] = parts.as_slice() else {
            return Err("Unrecognised sealed value".to_owned());
        };
        if *version != VERSION {
            return Err("Unrecognised sealed value".to_owned());
        }
        let iv = base64_url_decode(iv).map_err(|error| error.to_string())?;
        let tag = base64_url_decode(tag).map_err(|error| error.to_string())?;
        let ciphertext = base64_url_decode(ciphertext).map_err(|error| error.to_string())?;
        if iv.len() != 12 || tag.len() != 16 {
            return Err("Unrecognised sealed value".to_owned());
        }
        let mut combined = ciphertext;
        combined.extend_from_slice(&tag);
        let cipher = Aes256Gcm::new_from_slice(&self.key).expect("valid key");
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&iv), combined.as_slice())
            .map_err(|_| "Unrecognised sealed value".to_owned())?;
        String::from_utf8(plaintext).map_err(|error| error.to_string())
    }
}
