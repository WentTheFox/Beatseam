use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Sentinel meaning "no override; use the system clock".
const SYSTEM: i64 = i64::MIN;

static OVERRIDE_MS: AtomicI64 = AtomicI64::new(SYSTEM);

/// The current time in milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    let overridden = OVERRIDE_MS.load(Ordering::SeqCst);
    if overridden != SYSTEM {
        return overridden;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// Pin the clock at `ms` (used by the test hooks so TOTP windows can be advanced deterministically).
#[cfg(feature = "test-hooks")]
pub fn set_test_now_ms(ms: i64) {
    OVERRIDE_MS.store(ms, Ordering::SeqCst);
}
