pub mod accounts;
pub mod issues;
pub mod master;
pub mod photos;
pub mod plan;
pub mod report;
pub mod source;
pub mod time;
pub mod workers;

use std::path::PathBuf;

use chrono::Utc;
use db::import::ImportError;
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgConnection, PgPool};

use crate::report::{Outcome, Report};
use crate::source::Snapshot;

const SNAPSHOT_TRANSACTION: &str = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";
const SOURCE_MAX_CONNECTIONS: u32 = 1;

#[derive(Debug, Clone)]
pub struct ImportOptions {
    pub source_url: String,
    pub legacy_storage: Option<PathBuf>,
    pub target_storage: PathBuf,
    pub dry_run: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum LegacyError {
    #[error("gagal membaca database lama: {0}")]
    Source(#[source] sqlx::Error),
    #[error(transparent)]
    Import(#[from] ImportError),
    #[error("gagal menyalin foto: {0}")]
    Photo(#[from] std::io::Error),
}

pub async fn run(target: &PgPool, options: &ImportOptions) -> Result<Report, LegacyError> {
    db::import::ensure_empty(target).await?;
    let snapshot = read_snapshot(&options.source_url).await?;
    let mut plan = plan::build(&snapshot, Utc::now());
    let copies = photos::prepare(
        &plan.photos,
        options.legacy_storage.as_deref(),
        &mut plan.issues,
    )
    .await;
    plan.attach_photos(&copies);
    let mut report = Report {
        outcome: Outcome::DryRun,
        tables: Report::tables(&snapshot, &plan.batch),
        target_counts: Vec::new(),
        photos_requested: plan.photos.len(),
        photos_ready: copies.len(),
        photos_copied: 0,
        issues: plan.issues.clone(),
    };
    if plan.issues.has_blocking() {
        report.outcome = Outcome::Blocked;
        return Ok(report);
    }
    if options.dry_run {
        return Ok(report);
    }
    let written = photos::copy_all(&copies, &options.target_storage).await?;
    if let Err(error) = db::import::write(target, &plan.batch).await {
        photos::remove_all(&written).await;
        return Err(error.into());
    }
    report.outcome = Outcome::Written;
    report.photos_copied = written.len();
    report.target_counts = db::import::table_counts(target).await?;
    Ok(report)
}

async fn read_snapshot(source_url: &str) -> Result<Snapshot, LegacyError> {
    let pool = PgPoolOptions::new()
        .max_connections(SOURCE_MAX_CONNECTIONS)
        .connect(source_url)
        .await
        .map_err(LegacyError::Source)?;
    let mut conn = pool.acquire().await.map_err(LegacyError::Source)?;
    let snapshot = load_consistent(&mut conn)
        .await
        .map_err(LegacyError::Source);
    drop(conn);
    pool.close().await;
    snapshot
}

async fn load_consistent(conn: &mut PgConnection) -> Result<Snapshot, sqlx::Error> {
    sqlx::raw_sql(SNAPSHOT_TRANSACTION)
        .execute(&mut *conn)
        .await?;
    let snapshot = source::load(conn).await;
    sqlx::raw_sql("ROLLBACK").execute(&mut *conn).await?;
    snapshot
}
