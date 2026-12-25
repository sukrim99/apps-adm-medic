use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const MAX_FAILURES: usize = 5;
pub const WINDOW: Duration = Duration::from_secs(15 * 60);
const PRUNE_THRESHOLD: usize = 128;
const MAX_ENTRIES: usize = 1024;
const MAX_KEY_LEN: usize = 64;
const WARN_THROTTLE: Duration = Duration::from_secs(60);

struct FailureEntry {
    timestamps: Vec<Instant>,
    last_warn: Option<Instant>,
}

#[derive(Clone, Default)]
pub struct LoginRateLimiter {
    inner: Arc<Mutex<HashMap<String, FailureEntry>>>,
}

fn normalize_key(username: &str) -> String {
    username
        .trim()
        .to_ascii_lowercase()
        .chars()
        .take(MAX_KEY_LEN)
        .collect()
}

fn prune_all(guard: &mut HashMap<String, FailureEntry>, now: Instant) {
    guard.retain(|_, entry| {
        entry
            .timestamps
            .retain(|ts| now.saturating_duration_since(*ts) < WINDOW);
        !entry.timestamps.is_empty()
    });
}

impl LoginRateLimiter {
    fn lock_map(&self) -> MutexGuard<'_, HashMap<String, FailureEntry>> {
        self.inner.lock().unwrap_or_else(|e| {
            tracing::warn!("login rate limiter mutex poisoned; recovering inner state");
            e.into_inner()
        })
    }

    pub fn check_locked(&self, username: &str) -> bool {
        let key = normalize_key(username);
        let now = Instant::now();
        let mut guard = self.lock_map();
        if guard.len() > PRUNE_THRESHOLD {
            prune_all(&mut guard, now);
        }
        let Some(entry) = guard.get_mut(&key) else {
            return false;
        };
        entry
            .timestamps
            .retain(|ts| now.saturating_duration_since(*ts) < WINDOW);
        if entry.timestamps.is_empty() {
            guard.remove(&key);
            return false;
        }
        entry.timestamps.len() >= MAX_FAILURES
    }

    /// Returns `true` at most once per `WARN_THROTTLE` per username while locked.
    pub fn should_log_locked(&self, username: &str) -> bool {
        let key = normalize_key(username);
        let now = Instant::now();
        let mut guard = self.lock_map();
        let Some(entry) = guard.get_mut(&key) else {
            return true;
        };
        match entry.last_warn {
            Some(last) if now.saturating_duration_since(last) < WARN_THROTTLE => false,
            _ => {
                entry.last_warn = Some(now);
                true
            }
        }
    }

    pub fn record_failure(&self, username: &str) {
        let key = normalize_key(username);
        let now = Instant::now();
        let mut guard = self.lock_map();
        if guard.len() > PRUNE_THRESHOLD {
            prune_all(&mut guard, now);
        }
        if !guard.contains_key(&key) && guard.len() >= MAX_ENTRIES {
            prune_all(&mut guard, now);
            if guard.len() >= MAX_ENTRIES {
                let oldest_key = guard
                    .iter()
                    .min_by_key(|(_, entry)| entry.timestamps.last().copied())
                    .map(|(k, _)| k.clone());
                if let Some(evict) = oldest_key {
                    guard.remove(&evict);
                }
            }
        }
        let entry = guard.entry(key).or_insert_with(|| FailureEntry {
            timestamps: Vec::new(),
            last_warn: None,
        });
        entry
            .timestamps
            .retain(|ts| now.saturating_duration_since(*ts) < WINDOW);
        entry.timestamps.push(now);
    }

    pub fn clear(&self, username: &str) {
        let key = normalize_key(username);
        let mut guard = self.lock_map();
        guard.remove(&key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_locks_after_five_failures_and_clears_on_success() {
        let limiter = LoginRateLimiter::default();
        let user = "Admin";

        for _ in 0..4 {
            assert!(!limiter.check_locked(user));
            limiter.record_failure(user);
        }
        assert!(!limiter.check_locked(user));

        limiter.record_failure(user);
        assert!(limiter.check_locked("admin"));
        assert!(limiter.should_log_locked("admin"));
        assert!(!limiter.should_log_locked("admin"));
        assert!(!limiter.check_locked("dokter"));

        limiter.clear("ADMIN");
        assert!(!limiter.check_locked(user));
    }

    #[test]
    fn rate_limiter_caps_entries_and_key_length() {
        let limiter = LoginRateLimiter::default();
        for i in 0..(MAX_ENTRIES + 50) {
            limiter.record_failure(&format!("user_{i:05}_{}", "x".repeat(80)));
        }
        let guard = limiter.lock_map();
        assert!(guard.len() <= MAX_ENTRIES);
        assert!(guard.keys().all(|k| k.chars().count() <= MAX_KEY_LEN));
    }
}
