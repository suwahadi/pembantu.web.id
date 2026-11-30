use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub limit: u32,
    pub window: Duration,
}

pub const LOGIN_RULE: Rule = Rule {
    limit: 5,
    window: MINUTE,
};
pub const REGISTER_RULE: Rule = Rule {
    limit: 10,
    window: HOUR,
};
pub const CHARGE_RULE: Rule = Rule {
    limit: 10,
    window: Duration::from_secs(600),
};
pub const ACCOUNT_EMAIL_IP_RULE: Rule = Rule {
    limit: 10,
    window: HOUR,
};
pub const ACCOUNT_EMAIL_TARGET_RULE: Rule = Rule {
    limit: 3,
    window: HOUR,
};
pub const WEBHOOK_REJECTION_RULE: Rule = Rule {
    limit: 20,
    window: MINUTE,
};

#[derive(Debug, Clone, Copy)]
struct Window {
    started_at: Instant,
    hits: u32,
}

#[derive(Debug)]
pub struct RateLimiter {
    rule: Rule,
    windows: Mutex<HashMap<String, Window>>,
}

impl RateLimiter {
    pub fn new(rule: Rule) -> Self {
        Self {
            rule,
            windows: Mutex::new(HashMap::new()),
        }
    }

    pub fn is_blocked(&self, key: &str) -> bool {
        let rule = self.rule;
        self.with_windows(|windows| {
            windows.get(key).is_some_and(|window| {
                window.started_at.elapsed() < rule.window && window.hits >= rule.limit
            })
        })
    }

    pub fn record(&self, key: &str) {
        let rule = self.rule;
        self.with_windows(|windows| {
            windows.retain(|_, window| window.started_at.elapsed() < rule.window);
            let window = windows.entry(key.to_owned()).or_insert(Window {
                started_at: Instant::now(),
                hits: 0,
            });
            window.hits = window.hits.saturating_add(1);
        });
    }

    pub fn try_acquire(&self, key: &str) -> bool {
        if self.is_blocked(key) {
            return false;
        }
        self.record(key);
        true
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

#[derive(Debug)]
pub struct Limiters {
    pub login: RateLimiter,
    pub register: RateLimiter,
    pub charge: RateLimiter,
    pub webhook_rejections: RateLimiter,
    pub account_email_ip: RateLimiter,
    pub account_email_target: RateLimiter,
}

impl Default for Limiters {
    fn default() -> Self {
        Self {
            login: RateLimiter::new(LOGIN_RULE),
            register: RateLimiter::new(REGISTER_RULE),
            charge: RateLimiter::new(CHARGE_RULE),
            webhook_rejections: RateLimiter::new(WEBHOOK_REJECTION_RULE),
            account_email_ip: RateLimiter::new(ACCOUNT_EMAIL_IP_RULE),
            account_email_target: RateLimiter::new(ACCOUNT_EMAIL_TARGET_RULE),
        }
    }
}

pub fn throttle_key(ip: &str, email: &str) -> String {
    format!("{ip}|{}", email.trim().to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_limit_and_resets() {
        let limiter = RateLimiter::new(LOGIN_RULE);
        let key = throttle_key("1.2.3.4", "A@B.id");
        for _ in 0..LOGIN_RULE.limit {
            assert!(!limiter.is_blocked(&key));
            limiter.record(&key);
        }
        assert!(limiter.is_blocked(&key));
        limiter.reset(&key);
        assert!(!limiter.is_blocked(&key));
    }

    #[test]
    fn acquire_counts_each_attempt() {
        let limiter = RateLimiter::new(Rule {
            limit: 2,
            window: MINUTE,
        });
        assert!(limiter.try_acquire("ip"));
        assert!(limiter.try_acquire("ip"));
        assert!(!limiter.try_acquire("ip"));
        assert!(limiter.try_acquire("lain"));
    }

    #[test]
    fn expired_windows_do_not_block() {
        let limiter = RateLimiter::new(Rule {
            limit: 1,
            window: Duration::ZERO,
        });
        limiter.record("ip");
        assert!(!limiter.is_blocked("ip"));
    }

    #[test]
    fn keys_are_case_insensitive_on_email() {
        assert_eq!(
            throttle_key("ip", " Budi@X.id "),
            throttle_key("ip", "budi@x.id")
        );
    }
}
