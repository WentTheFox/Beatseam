use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _, SaltString, rand_core::OsRng};
use argon2::{Algorithm, Argon2, Params, Version};

// OWASP's argon2id baseline (19 MiB, 2 passes, 1 lane), matching apps/server's @node-rs/argon2 options.
fn argon2() -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(19_456, 2, 1, None).expect("valid argon2 params"))
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    argon2()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| error.to_string())
}

/// False for a wrong password and for a malformed stored hash alike.
pub fn verify_password(stored_hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        return false;
    };
    argon2().verify_password(password.as_bytes(), &parsed).is_ok()
}

/// Verifies against a throwaway hash so an unknown username takes as long as a real one.
pub async fn burn_password_time(password: &str) {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let dummy = DUMMY.get_or_init(|| hash_password("beatseam-dummy-password").unwrap_or_default()).clone();
    let password = password.to_owned();
    let _ = tokio::task::spawn_blocking(move || {
        let _ = verify_password(&dummy, &password);
    })
    .await;
}
