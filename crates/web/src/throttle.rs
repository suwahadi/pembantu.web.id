use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_ATTEMPTS: u32 = 5;
const WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy)]
struct Window {
    started_at: Instant,
    failures: u32,
}

#[derive(Debug, Default)]
pub struct LoginThrottle {
    windows: Mutex<HashMap<String, Window>>,
}

impl LoginThrottle {
    pub fn is_blocked(&self, key: &str) -> bool {
        self.with_windows(|windows| {
            windows.get(key).is_some_and(|window| {
                window.started_at.elapsed() < WINDOW && window.failures >= MAX_ATTEMPTS
            })
        })
    }

    pub fn record_failure(&self, key: &str) {
        self.with_windows(|windows| {
            windows.retain(|_, window| window.started_at.elapsed() < WINDOW);
            let window = windows.entry(key.to_owned()).or_insert(Window {
                started_at: Instant::now(),
                failures: 0,
            });
            window.failures = window.failures.saturating_add(1);
        });
    }

    pub fn reset(&self, key: &str) {
        self.with_windows(|windows| {
            windows.remove(key);
        });
    }

    fn with_windows<T>(&self, action: impl FnOnce(&mut HashMap<String, Window>) -> T) -> T {
        let mut guard = match self.windows.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        action(&mut guard)
    }
}

pub fn throttle_key(ip: &str, email: &str) -> String {
    format!("{ip}|{}", email.trim().to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_max_failures_and_resets() {
        let throttle = LoginThrottle::default();
        let key = throttle_key("1.2.3.4", "A@B.id");
        for _ in 0..MAX_ATTEMPTS {
            assert!(!throttle.is_blocked(&key));
            throttle.record_failure(&key);
        }
        assert!(throttle.is_blocked(&key));
        throttle.reset(&key);
        assert!(!throttle.is_blocked(&key));
    }

    #[test]
    fn keys_are_case_insensitive_on_email() {
        assert_eq!(
            throttle_key("ip", " Budi@X.id "),
            throttle_key("ip", "budi@x.id")
        );
    }
}
