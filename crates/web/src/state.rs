use std::sync::Arc;

use db::PgPool;
use domain::password::{self, HashError};
use midtrans::{MidtransClient, MidtransError};

use crate::config::AppConfig;
use crate::storage::Storage;
use crate::throttle::Limiters;

const TIMING_GUARD_SECRET: &str = "timing-guard-never-matches";

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error(transparent)]
    Hash(#[from] HashError),
    #[error(transparent)]
    Midtrans(#[from] MidtransError),
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<AppConfig>,
    pub limiters: Arc<Limiters>,
    pub asset_version: Arc<str>,
    pub timing_guard_hash: Arc<str>,
    pub storage: Arc<Storage>,
    pub midtrans: Arc<MidtransClient>,
}

impl AppState {
    pub fn new(pool: PgPool, config: AppConfig) -> Result<Self, StateError> {
        let asset_version = chrono::Utc::now().timestamp().to_string();
        let timing_guard_hash = password::hash(TIMING_GUARD_SECRET)?;
        let storage = Arc::new(Storage::new(config.storage_dir.clone()));
        let midtrans = Arc::new(MidtransClient::new(config.midtrans.clone())?);
        Ok(Self {
            storage,
            midtrans,
            pool,
            config: Arc::new(config),
            limiters: Arc::new(Limiters::default()),
            asset_version: asset_version.into(),
            timing_guard_hash: timing_guard_hash.into(),
        })
    }
}
