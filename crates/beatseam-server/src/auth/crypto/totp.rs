use beatseam_api::encoding::base64_url_decode;
use hmac::{Hmac, Mac as _};
use rand::RngCore as _;
use rand::rngs::OsRng;
use sha1::Sha1;

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
pub const TOTP_PERIOD_SECONDS: i64 = 30;
const DIGITS: u32 = 6;

pub fn base32_encode(bytes: &[u8]) -> String {
    let mut bits = 0u32;
    let mut value = 0u32;
    let mut out = String::new();
    for &byte in bytes {
        value = (value << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            out.push(BASE32[((value >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(BASE32[((value << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn base32_decode(text: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut bits = 0u32;
    let mut value = 0u32;
    for ch in text.chars().filter(|ch| !matches!(ch, ' ' | '\t' | '\n' | '\r' | '=' | '-')) {
        let ch = ch.to_ascii_uppercase();
        let Some(index) = BASE32.iter().position(|symbol| char::from(*symbol) == ch) else {
            return Err("Invalid base32".to_owned());
        };
        value = (value << 5) | index as u32;
        bits += 5;
        if bits >= 8 {
            bytes.push(((value >> (bits - 8)) & 255) as u8);
            bits -= 8;
        }
    }
    Ok(bytes)
}

/// A fresh 160-bit secret, base32-encoded (what authenticator apps expect).
pub fn generate_totp_secret() -> String {
    let mut bytes = [0u8; 20];
    OsRng.fill_bytes(&mut bytes);
    base32_encode(&bytes)
}

/// RFC 4226 HOTP over HMAC-SHA1.
pub fn hotp(secret: &[u8], counter: u64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(secret).expect("any key length");
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = (digest[digest.len() - 1] & 0x0f) as usize;
    let code = (u32::from_be_bytes([
        digest[offset],
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]) & 0x7fff_ffff)
        % 10_u32.pow(DIGITS);
    format!("{code:0width$}", width = DIGITS as usize)
}

pub fn totp_step(time_ms: i64) -> i64 {
    time_ms / 1000 / TOTP_PERIOD_SECONDS
}

/// Checks a code against the current time step and one step either side. Returns the matched step, or `None`.
pub fn verify_totp(base32_secret: &str, code: &str, time_ms: i64, last_used_step: Option<i64>) -> Option<i64> {
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let secret = base32_decode(base32_secret).ok()?;
    let current = totp_step(time_ms);
    for step in [current, current - 1, current + 1] {
        if last_used_step.is_some_and(|last| step <= last) {
            continue;
        }
        if hotp(&secret, step as u64) == code {
            return Some(step);
        }
    }
    None
}

/// The otpauth:// URI authenticator apps import.
pub fn totp_uri(secret: &str, account_name: &str, issuer: &str) -> String {
    let encode = |value: &str| url::form_urlencoded::byte_serialize(value.as_bytes()).collect::<String>();
    format!(
        "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm=SHA1&digits={}&period={}",
        encode(issuer),
        encode(account_name),
        secret,
        encode(issuer),
        DIGITS,
        TOTP_PERIOD_SECONDS
    )
}

#[allow(dead_code)]
fn _keep_base64_import_used(value: &str) -> Result<Vec<u8>, String> {
    base64_url_decode(value).map_err(|error| error.to_string())
}
