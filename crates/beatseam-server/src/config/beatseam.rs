use laravel::config::Section;

/// The Beatseam settings, read from the same environment variables as the TS server (`apps/server`).
#[derive(Clone, Section)]
pub struct BeatseamConfig {
    /// Directory mounted as the library root (containing `Music/`, `Lyrics/`, ...).
    #[env("BEATSEAM_LIBRARY_ROOT", default = "/music")]
    pub library_root: String,
    /// Top-level subdirectory names under `library_root` that hold only `.lrc` files.
    #[env("BEATSEAM_LYRICS_ROOTS", separator = ",", default = vec![])]
    pub lyrics_roots: Vec<String>,
    /// Writable directory for generated files (secret key, ...).
    #[env("BEATSEAM_DATA_DIR", default = "./data")]
    pub data_dir: String,
    /// If set, the first sign-up must present it. `none` opens setup without a token; empty generates one.
    #[env("BEATSEAM_SETUP_TOKEN")]
    pub setup_token: Option<String>,
    /// Public origins the web app is served from, comma-separated.
    #[env("BEATSEAM_ORIGIN", separator = ",", default = vec![])]
    pub origins: Vec<String>,
    /// Whether to scan the library on startup.
    #[env("BEATSEAM_SCAN_ON_START", default = true)]
    pub scan_on_start: bool,
    /// Requests per minute allowed on sign-in endpoints.
    #[env("BEATSEAM_AUTH_RATE_LIMIT", default = 10)]
    pub auth_rate_limit: u32,
    /// How long one device-code wait request is held open before answering `pending`, in milliseconds.
    #[env("BEATSEAM_DEVICE_WAIT_MS", default = 25_000)]
    pub device_wait_ms: u64,
    /// Base backoff between scan job retries, in milliseconds.
    #[env("BEATSEAM_SCAN_BACKOFF_MS", default = 30_000)]
    pub scan_backoff_ms: u64,
    /// Number of scan workers.
    #[env("BEATSEAM_SCAN_WORKERS", default = 2)]
    pub scan_workers: usize,
    /// Maximum scan attempts per track job.
    #[env("BEATSEAM_SCAN_MAX_ATTEMPTS", default = 3)]
    pub scan_max_attempts: u32,
    /// Optional built web app directory to serve.
    #[env("BEATSEAM_WEB_DIST")]
    pub web_dist: Option<String>,
    /// Secret key material for sealing TOTP secrets and Last.fm session keys.
    #[env("BEATSEAM_SECRET_KEY")]
    pub secret_key: Option<String>,
    /// Your own Last.fm API application, instead of Beatseam's shared one.
    #[env("BEATSEAM_LASTFM_API_KEY")]
    pub lastfm_api_key: Option<String>,
    #[env("BEATSEAM_LASTFM_API_SECRET")]
    pub lastfm_api_secret: Option<String>,
    /// Test hook: a stand-in for Last.fm's API. Only read by a `test-hooks` build.
    #[env("BEATSEAM_TEST_LASTFM_URL")]
    pub test_lastfm_url: Option<String>,
    /// Test hook: basenames whose audio analysis should fail with `analysis failed (test hook)`.
    #[env("BEATSEAM_TEST_FAIL_ANALYSIS", separator = ",", default = vec![])]
    pub test_fail_analysis: Vec<String>,
}

impl BeatseamConfig {
    /// The generated first-run setup token, when neither configured nor open setup.
    pub fn open_setup(&self) -> bool {
        self.setup_token.as_deref().is_some_and(|value| value.eq_ignore_ascii_case("none"))
    }
}
