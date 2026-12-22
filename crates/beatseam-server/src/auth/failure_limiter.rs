use std::collections::HashMap;
use std::sync::Mutex;

/// Counts failed sign-in attempts per key (an account, an address) inside a window, in memory.
pub struct FailureLimiter {
    entries: Mutex<HashMap<String, Entry>>,
    window_ms: i64,
}

struct Entry {
    count: u32,
    reset_at: i64,
}

impl FailureLimiter {
    pub fn new(window_ms: i64) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            window_ms,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn is_blocked(&self, key: &str, max: u32, now_ms: i64) -> bool {
        let entries = self.lock();
        entries
            .get(key)
            .is_some_and(|entry| entry.reset_at > now_ms && entry.count >= max)
    }

    pub fn record_failure(&self, key: &str, now_ms: i64) {
        let mut entries = self.lock();
        if let Some(entry) = entries.get_mut(key)
            && entry.reset_at > now_ms
        {
            entry.count += 1;
            return;
        }
        if entries.len() > 10_000 {
            entries.retain(|_, entry| entry.reset_at > now_ms);
        }
        entries.insert(
            key.to_owned(),
            Entry {
                count: 1,
                reset_at: now_ms + self.window_ms,
            },
        );
    }

    pub fn clear(&self, key: &str) {
        self.lock().remove(key);
    }
}
