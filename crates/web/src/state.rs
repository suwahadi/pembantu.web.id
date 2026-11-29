use std::sync::Arc;

use db::PgPool;
use domain::password::{self, HashError};
use midtrans::MidtransClient;

use crate::config::{AppConfig, BusinessRules};
use crate::settings::{EmailSettings, SettingsError, SettingsHub, SiteInfo};
use crate::storage::Storage;
use crate::throttle::Limiters;

const TIMING_GUARD_SECRET: &str = "timing-guard-never-matches";

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error(transparent)]
    Hash(#[from] HashError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<AppConfig>,
    pub limiters: Arc<Limiters>,
    pub asset_version: Arc<str>,
    pub timing_guard_hash: Arc<str>,
    pub storage: Arc<Storage>,
    pub settings: Arc<SettingsHub>,
}

impl AppState {
    pub fn new(pool: PgPool, config: AppConfig) -> Result<Self, StateError> {
        let asset_version = chrono::Utc::now().timestamp().to_string();
        let timing_guard_hash = password::hash(TIMING_GUARD_SECRET)?;
        let storage = Arc::new(Storage::new(config.storage_dir.clone()));
        let config = Arc::new(config);
        let settings = Arc::new(SettingsHub::new(Arc::clone(&config))?);
        Ok(Self {
            storage,
            settings,
            pool,
            config,
            limiters: Arc::new(Limiters::default()),
            asset_version: asset_version.into(),
            timing_guard_hash: timing_guard_hash.into(),
        })
    }

    pub async fn load_settings(&self) -> Result<(), SettingsError> {
        self.settings.reload(&self.pool).await
    }

    pub fn midtrans(&self) -> Arc<MidtransClient> {
        Arc::clone(&self.settings.current().midtrans)
    }

    pub fn business(&self) -> BusinessRules {
        self.settings.current().business
    }

    pub fn site(&self) -> Arc<SiteInfo> {
        Arc::clone(&self.settings.current().site)
    }

    pub fn email(&self) -> Arc<EmailSettings> {
        Arc::clone(&self.settings.current().email)
    }
}
