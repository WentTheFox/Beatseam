use std::path::Path;

use crate::config::BeatseamConfig;

pub const SESSION_COOKIE: &str = "beatseam_session";
pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;
pub const MINUTE_MS: i64 = 60_000;

#[derive(Clone, Debug)]
pub struct AuthConfig {
    /// Configured public origins (trimmed of trailing slashes).
    pub origins: Vec<String>,
    pub rp_name: &'static str,
    /// If set, the very first sign-up must present it.
    pub setup_token: Option<String>,
    /// `BEATSEAM_SETUP_TOKEN=none`: anyone may make the first account.
    pub open_setup: bool,
    pub session_ttl_ms: i64,
    pub mfa_ttl_ms: i64,
    pub invite_ttl_ms: i64,
    pub fresh_auth_ms: i64,
    pub session_max_age_ms: i64,
    pub max_mfa_attempts: u32,
    pub max_failures_per_account: u32,
    pub max_failures_per_address: u32,
    pub failure_window_ms: i64,
    pub setup_grace_ms: i64,
    pub device_code_ttl_ms: i64,
    pub device_token_idle_ms: i64,
    pub device_wait_ms: u64,
    pub auth_rate_limit: u32,
    pub secret_key_material: String,
}

impl AuthConfig {
    pub fn from_beatseam(beatseam: &BeatseamConfig) -> Self {
        let origins = beatseam
            .origins
            .iter()
            .map(|origin| origin.trim().trim_end_matches('/').to_owned())
            .filter(|origin| !origin.is_empty())
            .collect();
        let setup = beatseam.setup_token.clone().filter(|value| !value.is_empty());
        let open_setup = setup.as_deref().is_some_and(|value| value.eq_ignore_ascii_case("none"));
        let setup_token = if open_setup { None } else { setup };

        Self {
            origins,
            rp_name: "Beatseam",
            setup_token,
            open_setup,
            session_ttl_ms: 30 * DAY_MS,
            mfa_ttl_ms: 5 * MINUTE_MS,
            invite_ttl_ms: 7 * DAY_MS,
            fresh_auth_ms: 10 * MINUTE_MS,
            session_max_age_ms: 90 * DAY_MS,
            max_mfa_attempts: 5,
            max_failures_per_account: 20,
            max_failures_per_address: 100,
            failure_window_ms: 15 * MINUTE_MS,
            setup_grace_ms: 15 * MINUTE_MS,
            device_code_ttl_ms: 10 * MINUTE_MS,
            device_token_idle_ms: 180 * DAY_MS,
            device_wait_ms: beatseam.device_wait_ms,
            auth_rate_limit: beatseam.auth_rate_limit,
            secret_key_material: load_secret_key(
                beatseam.secret_key.as_deref().filter(|key| !key.is_empty()),
                &beatseam.data_dir,
            ),
        }
    }

    /// The origins a request may legitimately come from: the configured ones, else the one it was addressed to.
    pub fn allowed_origins(&self, request: &laravel::http::Request) -> Vec<String> {
        if !self.origins.is_empty() {
            return self.origins.clone();
        }
        vec![request.origin()]
    }

    /// Which of the allowed origins this request was made from: its Origin header, else the one whose host
    /// matches the Host (or X-Forwarded-Host) header, else the first.
    pub fn request_origin(&self, request: &laravel::http::Request) -> String {
        let allowed = self.allowed_origins(request);
        if let Some(origin) = request.header("origin")
            && allowed.iter().any(|candidate| candidate == origin)
        {
            return origin.to_owned();
        }
        let forwarded = request
            .header("x-forwarded-host")
            .and_then(|value| value.split(',').next())
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let host = forwarded
            .or_else(|| request.header("host"))
            .unwrap_or_default()
            .to_lowercase();
        let host_matches = allowed.iter().find(|candidate| {
            url::Url::parse(candidate)
                .ok()
                .and_then(|url| url.host_str().map(str::to_lowercase))
                .is_some_and(|candidate_host| candidate_host == host)
        });
        host_matches
            .cloned()
            .unwrap_or_else(|| allowed.first().cloned().unwrap_or_else(|| request.origin()))
    }

    /// The passkey relying-party ID: the hostname of the origin in use.
    pub fn rp_id(&self, request: &laravel::http::Request) -> String {
        url::Url::parse(&self.request_origin(request))
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "localhost".to_owned())
    }

    /// Cookies are Secure whenever the site is served over https.
    pub fn secure_cookies(&self, request: &laravel::http::Request) -> bool {
        self.request_origin(request).starts_with("https://")
    }
}

/// `BEATSEAM_SECRET_KEY` if set, otherwise a random key generated once and kept in the data directory.
pub fn load_secret_key(configured: Option<&str>, data_dir: &str) -> String {
    if let Some(key) = configured {
        return key.to_owned();
    }
    let dir = Path::new(data_dir);
    let key_file = dir.join("secret.key");
    if let Ok(contents) = std::fs::read_to_string(&key_file) {
        let trimmed = contents.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    let _ = std::fs::create_dir_all(dir);
    let bytes: [u8; 32] = rand::random();
    let key: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&key_file) {
        Ok(mut file) => {
            use std::io::Write as _;
            let _ = file.write_all(format!("{key}\n").as_bytes());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600));
            }
            key
        }
        Err(_) => std::fs::read_to_string(&key_file)
            .map(|contents| contents.trim().to_owned())
            .unwrap_or(key),
    }
}
