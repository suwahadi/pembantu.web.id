use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use midtrans::MidtransConfig;

const DEFAULT_BIND: &str = "0.0.0.0:8080";
const DEFAULT_STATIC_DIR: &str = "static";
const DEFAULT_STORAGE_DIR: &str = "storage";
const DEFAULT_SESSION_IDLE_MINUTES: u64 = 120;
const DEFAULT_REMEMBER_DAYS: u64 = 30;
const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_DAY: u64 = 86_400;
const DEFAULT_PLATFORM_FEE_BPS: &str = "500";
const DEFAULT_CONTRACT_SIGN_HOURS: &str = "48";
const DEFAULT_PAYMENT_EXPIRY_MINUTES: &str = "1440";
const DEFAULT_RECONCILE_AFTER_MINUTES: &str = "30";
const DEFAULT_JOB_INTERVAL_SECONDS: &str = "900";
const DEFAULT_AUTO_CONFIRM_HOURS: &str = "72";
const DEFAULT_DISPUTE_WINDOW_HOURS: &str = "24";
const TEST_SERVER_KEY: &str = "test-server-key";
const TEST_SIGNATURE_SECRET: &str = "test-signature-secret";
const TEST_SETTINGS_KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

#[derive(Debug, Clone, Default)]
pub struct EmailEnv {
    pub enabled: bool,
    pub api_key: Option<String>,
    pub sender_name: Option<String>,
    pub sender_address: Option<String>,
    pub reply_to: Option<String>,
    pub api_url_override: Option<String>,
}

impl EmailEnv {
    fn from_env() -> Result<Self, ConfigError> {
        Ok(Self {
            enabled: parse_or("EMAIL_NOTIFICATIONS_ENABLED", "false")?,
            api_key: optional("BREVO_API_KEY"),
            sender_name: optional("EMAIL_SENDER_NAME"),
            sender_address: optional("EMAIL_SENDER_ADDRESS"),
            reply_to: optional("EMAIL_REPLY_TO"),
            api_url_override: optional("BREVO_API_URL"),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BusinessRules {
    pub platform_fee_bps: i64,
    pub contract_sign_hours: i64,
    pub payment_expiry_minutes: u32,
    pub reconcile_after_minutes: i32,
    pub job_interval: Duration,
    pub auto_confirm_hours: i32,
    pub dispute_window_hours: i32,
}

impl BusinessRules {
    fn from_env() -> Result<Self, ConfigError> {
        let platform_fee_bps = parse_or("PLATFORM_FEE_BPS", DEFAULT_PLATFORM_FEE_BPS)?;
        if !(0..=domain::pricing::BASIS_POINTS).contains(&platform_fee_bps) {
            return Err(ConfigError::Invalid {
                name: "PLATFORM_FEE_BPS",
                value: platform_fee_bps.to_string(),
            });
        }
        Ok(Self {
            platform_fee_bps,
            contract_sign_hours: parse_or(
                "CONTRACT_AGENCY_SIGN_HOURS",
                DEFAULT_CONTRACT_SIGN_HOURS,
            )?,
            payment_expiry_minutes: parse_or(
                "PAYMENT_EXPIRY_MINUTES",
                DEFAULT_PAYMENT_EXPIRY_MINUTES,
            )?,
            reconcile_after_minutes: parse_or(
                "PAYMENT_RECONCILE_AFTER_MINUTES",
                DEFAULT_RECONCILE_AFTER_MINUTES,
            )?,
            job_interval: Duration::from_secs(parse_or(
                "JOB_INTERVAL_SECONDS",
                DEFAULT_JOB_INTERVAL_SECONDS,
            )?),
            auto_confirm_hours: parse_or("AUTO_CONFIRM_HOURS", DEFAULT_AUTO_CONFIRM_HOURS)?,
            dispute_window_hours: parse_or("DISPUTE_WINDOW_HOURS", DEFAULT_DISPUTE_WINDOW_HOURS)?,
        })
    }

    fn defaults() -> Self {
        Self {
            platform_fee_bps: domain::pricing::DEFAULT_FEE_BPS,
            contract_sign_hours: 48,
            payment_expiry_minutes: 1440,
            reconcile_after_minutes: 30,
            job_interval: Duration::from_secs(900),
            auto_confirm_hours: 72,
            dispute_window_hours: 24,
        }
    }
}

fn midtrans_from_env() -> Result<MidtransConfig, ConfigError> {
    Ok(MidtransConfig {
        is_production: parse_or("MIDTRANS_IS_PRODUCTION", "false")?,
        merchant_id: optional("MIDTRANS_MERCHANT_ID"),
        client_key: optional("MIDTRANS_CLIENT_KEY"),
        server_key: optional("MIDTRANS_SERVER_KEY").unwrap_or_default(),
        signature_secret_key: optional("MIDTRANS_SIGNATURE_SECRET_KEY"),
        sanitize: parse_or("MIDTRANS_SANITIZE", "true")?,
        three_ds: parse_or("MIDTRANS_3DS", "true")?,
        api_url_override: optional("MIDTRANS_API_URL"),
    })
}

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
    pub business: BusinessRules,
    pub midtrans: MidtransConfig,
    pub email: EmailEnv,
    pub settings_key: Option<String>,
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
            business: BusinessRules::from_env()?,
            midtrans: midtrans_from_env()?,
            email: EmailEnv::from_env()?,
            settings_key: optional("SETTINGS_ENCRYPTION_KEY"),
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
            business: BusinessRules::defaults(),
            midtrans: MidtransConfig {
                is_production: false,
                merchant_id: None,
                client_key: None,
                server_key: TEST_SERVER_KEY.to_owned(),
                signature_secret_key: Some(TEST_SIGNATURE_SECRET.to_owned()),
                sanitize: true,
                three_ds: true,
                api_url_override: None,
            },
            email: EmailEnv::default(),
            settings_key: Some(TEST_SETTINGS_KEY.to_owned()),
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
