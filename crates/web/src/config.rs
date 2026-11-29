use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

const DEFAULT_BIND: &str = "0.0.0.0:8080";
const DEFAULT_STATIC_DIR: &str = "static";
const DEFAULT_STORAGE_DIR: &str = "storage";
const DEFAULT_SESSION_IDLE_MINUTES: u64 = 120;
const DEFAULT_REMEMBER_DAYS: u64 = 30;
const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_DAY: u64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Development,
    Production,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("variabel lingkungan {0} wajib diisi")]
    Missing(&'static str),
    #[error("nilai variabel lingkungan {name} tidak valid: {value}")]
    Invalid { name: &'static str, value: String },
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub environment: Environment,
    pub database_url: String,
    pub bind_addr: SocketAddr,
    pub static_dir: PathBuf,
    pub storage_dir: PathBuf,
    pub session_idle: Duration,
    pub remember_me: Duration,
    pub trust_proxy: bool,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Ok(Self {
            environment: parse_environment()?,
            database_url: required("DATABASE_URL")?,
            bind_addr: parse_or("APP_BIND", DEFAULT_BIND)?,
            static_dir: PathBuf::from(
                optional("STATIC_DIR").unwrap_or_else(|| DEFAULT_STATIC_DIR.into()),
            ),
            storage_dir: PathBuf::from(
                optional("STORAGE_DIR").unwrap_or_else(|| DEFAULT_STORAGE_DIR.into()),
            ),
            session_idle: Duration::from_secs(
                parse_or::<u64>(
                    "SESSION_IDLE_MINUTES",
                    &DEFAULT_SESSION_IDLE_MINUTES.to_string(),
                )? * SECONDS_PER_MINUTE,
            ),
            remember_me: Duration::from_secs(
                parse_or::<u64>("REMEMBER_ME_DAYS", &DEFAULT_REMEMBER_DAYS.to_string())?
                    * SECONDS_PER_DAY,
            ),
            trust_proxy: parse_or("TRUST_PROXY", "false")?,
        })
    }

    pub fn for_tests(database_url: String, storage_dir: PathBuf) -> Self {
        Self {
            storage_dir,
            environment: Environment::Development,
            database_url,
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            static_dir: PathBuf::from(DEFAULT_STATIC_DIR),
            session_idle: Duration::from_secs(DEFAULT_SESSION_IDLE_MINUTES * SECONDS_PER_MINUTE),
            remember_me: Duration::from_secs(DEFAULT_REMEMBER_DAYS * SECONDS_PER_DAY),
            trust_proxy: false,
        }
    }

    pub fn is_production(&self) -> bool {
        self.environment == Environment::Production
    }
}

fn optional(name: &'static str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn required(name: &'static str) -> Result<String, ConfigError> {
    optional(name).ok_or(ConfigError::Missing(name))
}

fn parse_or<T: std::str::FromStr>(name: &'static str, default: &str) -> Result<T, ConfigError> {
    let raw = optional(name).unwrap_or_else(|| default.to_owned());
    raw.parse::<T>()
        .map_err(|_| ConfigError::Invalid { name, value: raw })
}

fn parse_environment() -> Result<Environment, ConfigError> {
    match optional("APP_ENV").as_deref() {
        None | Some("development") => Ok(Environment::Development),
        Some("production") => Ok(Environment::Production),
        Some(other) => Err(ConfigError::Invalid {
            name: "APP_ENV",
            value: other.to_owned(),
        }),
    }
}
