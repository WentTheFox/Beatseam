use app::config::BeatseamConfig;
use laravel::config::Env;

use laravel::testing::prelude::*;

#[laravel::test]
async fn beatseam_settings_are_discovered_by_the_application(app: Application) {
    let config = app.config().section::<BeatseamConfig>();
    assert_eq!(config.library_root, "/music");
    assert!(config.scan_on_start);
}

#[laravel::test]
fn beatseam_settings_read_the_ts_server_environment_variables() {
    let env = Env::from_iter([
        ("BEATSEAM_LIBRARY_ROOT", "/music"),
        ("BEATSEAM_LYRICS_ROOTS", "Lyrics, Translations"),
        ("BEATSEAM_SCAN_ON_START", "false"),
        ("BEATSEAM_AUTH_RATE_LIMIT", "1000"),
        ("BEATSEAM_DEVICE_WAIT_MS", "1500"),
        ("BEATSEAM_SCAN_BACKOFF_MS", "0"),
    ]);
    let config = BeatseamConfig::from_env(&env);

    assert_eq!(config.library_root, "/music");
    assert_eq!(config.lyrics_roots, ["Lyrics", "Translations"]);
    assert!(!config.scan_on_start);
    assert_eq!(config.auth_rate_limit, 1000);
    assert_eq!(config.device_wait_ms, 1500);
    assert_eq!(config.scan_backoff_ms, 0);
}
