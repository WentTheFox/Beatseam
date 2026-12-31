use rand::RngCore as _;
use rand::rngs::OsRng;
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;

use beatseam_api::encoding::base64_url_encode;

/// A random URL-safe secret (session cookie, device token, invite link, device code). 256 bits by default.
pub fn generate_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buffer);
    base64_url_encode(&buffer)
}

/// Tokens are high-entropy random strings, so a plain SHA-256 is enough to store them.
pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn constant_time_equals(a: &str, b: &str) -> bool {
    let left = a.as_bytes();
    let right = b.as_bytes();
    left.len() == right.len() && bool::from(left.ct_eq(right))
}

pub fn uuid_v4() -> String {
    uuid::Uuid::new_v4().to_string()
}
