use rand::Rng as _;
use rand::rngs::OsRng;

use super::tokens::hash_token;

// No 0/O/1/I/L, which get misread when copied off paper.
const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const RECOVERY_CODE_COUNT: usize = 10;

/// `XXXX-XXXX`: a short code a person reads off one screen and types into another (device sign-in).
pub fn generate_user_code() -> String {
    let mut rng = OsRng;
    let mut pick = || char::from(ALPHABET[rng.gen_range(0..ALPHABET.len())]);
    let first: String = (0..4).map(|_| pick()).collect();
    let second: String = (0..4).map(|_| pick()).collect();
    format!("{first}-{second}")
}

/// `XXXXX-XXXXX`: 10 characters from a 31-symbol alphabet, about 49 bits.
pub fn generate_recovery_code() -> String {
    let mut rng = OsRng;
    let mut pick = || char::from(ALPHABET[rng.gen_range(0..ALPHABET.len())]);
    let first: String = (0..5).map(|_| pick()).collect();
    let second: String = (0..5).map(|_| pick()).collect();
    format!("{first}-{second}")
}

pub fn generate_recovery_codes(count: usize) -> Vec<String> {
    (0..count).map(|_| generate_recovery_code()).collect()
}

/// Case, dashes and spaces don't matter when typing a code back in.
pub fn normalize_recovery_code(input: &str) -> String {
    input
        .to_ascii_uppercase()
        .chars()
        .filter(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit())
        .collect()
}

pub fn hash_recovery_code(code: &str) -> String {
    hash_token(&normalize_recovery_code(code))
}
