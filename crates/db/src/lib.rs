pub mod account_tokens;
pub mod admin;
pub mod agencies;
pub mod audit;
pub mod banks;
pub mod catalog;
pub mod content;
pub mod contracts;
pub mod disputes;
pub mod email_preferences;
pub mod email_queue;
pub mod error;
pub mod events;
pub mod flow;
pub mod housekeeping;
pub mod import;
pub mod jobs;
pub mod ledger;
pub mod locations;
pub mod media;
pub mod notifications;
pub mod orders;
pub mod pagination;
pub mod payments;
pub mod reports;
pub mod reviews;
pub mod seed;
pub mod settings;
pub mod stats;
pub mod transfers;
pub mod users;
pub mod workers;

pub use error::DbError;
pub use sqlx::PgPool;

use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;

pub static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

const MAX_CONNECTIONS: u32 = 20;
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

pub async fn connect(database_url: &str) -> Result<PgPool, DbError> {
    let pool = PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect(database_url)
        .await?;
    Ok(pool)
}

pub async fn migrate(pool: &PgPool) -> Result<(), DbError> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

pub async fn ping(pool: &PgPool) -> Result<(), DbError> {
    sqlx::query("SELECT 1").execute(pool).await?;
    Ok(())
}
