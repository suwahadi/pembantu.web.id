use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use legacy::ImportOptions;
use legacy::report::Outcome;
use sqlx::{Connection, PgConnection, PgPool};
use testkit::{TestApp, TestResult};

const FIXTURE: &str = include_str!("fixtures/laravel.sql");
const LEGACY_PHOTO: &str = "workers/1700000000_abcdEFGH.jpg";
const JPEG_BYTES: [u8; 10] = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];

struct LegacyDatabase {
    admin_url: String,
    name: String,
}

impl LegacyDatabase {
    async fn create() -> TestResult<Self> {
        let admin_url = std::env::var("DATABASE_URL")?;
        let name = format!("legacy_{}", uuid_suffix());
        let mut admin = PgConnection::connect(&admin_url).await?;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .execute(&mut admin)
            .await?;
        let database = Self { admin_url, name };
        let mut source = PgConnection::connect(&database.url()?).await?;
        sqlx::raw_sql(FIXTURE).execute(&mut source).await?;
        source.close().await?;
        Ok(database)
    }

    fn url(&self) -> TestResult<String> {
        let (base, _) = self
            .admin_url
            .rsplit_once('/')
            .ok_or("DATABASE_URL tidak valid")?;
        Ok(format!("{base}/{}", self.name))
    }

    async fn drop(self) -> TestResult {
        let mut admin = PgConnection::connect(&self.admin_url).await?;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.name
        )))
        .execute(&mut admin)
        .await?;
        Ok(())
    }
}

fn uuid_suffix() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("pembantu-import-{name}-{}", uuid_suffix()))
}

async fn legacy_storage() -> TestResult<PathBuf> {
    let root = scratch("legacy");
    let photo = root.join(LEGACY_PHOTO);
    if let Some(parent) = photo.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&photo, JPEG_BYTES).await?;
    Ok(root)
}

fn options(
    source_url: String,
    legacy_storage: &Path,
    target: &Path,
    dry_run: bool,
) -> ImportOptions {
    ImportOptions {
        source_url,
        legacy_storage: Some(legacy_storage.to_path_buf()),
        target_storage: target.to_path_buf(),
        dry_run,
    }
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn imports_laravel_accounts_and_catalog(pool: PgPool) -> TestResult {
    let source = LegacyDatabase::create().await?;
    let legacy_root = legacy_storage().await?;
    let target_root = scratch("target");
    let source_url = source.url()?;

    let dry = legacy::run(
        &pool,
        &options(source_url.clone(), &legacy_root, &target_root, true),
    )
    .await?;
    assert_eq!(dry.outcome, Outcome::DryRun);
    assert_eq!(
        db::import::table_counts(&pool)
            .await?
            .iter()
            .map(|count| count.rows)
            .sum::<i64>(),
        0
    );

    let report = legacy::run(
        &pool,
        &options(source_url.clone(), &legacy_root, &target_root, false),
    )
    .await?;
    assert_eq!(report.outcome, Outcome::Written);
    assert_eq!(report.photos_copied, 1);
    assert_imported_rows(&pool).await?;
    assert_mapped_values(&pool).await?;

    let rerun = legacy::run(
        &pool,
        &options(source_url, &legacy_root, &target_root, true),
    )
    .await;
    assert!(rerun.is_err());

    assert_app_serves_imported_data(pool, &target_root).await?;
    source.drop().await?;
    tokio::fs::remove_dir_all(&legacy_root).await?;
    tokio::fs::remove_dir_all(&target_root).await?;
    Ok(())
}

async fn assert_imported_rows(pool: &PgPool) -> TestResult {
    let counts = db::import::table_counts(pool).await?;
    let rows = |table: &str| {
        counts
            .iter()
            .find(|count| count.table == table)
            .map(|count| count.rows)
    };
    assert_eq!(rows("users"), Some(13));
    assert_eq!(rows("agencies"), Some(2));
    assert_eq!(rows("bank_accounts"), Some(4));
    assert_eq!(rows("workers"), Some(10));
    assert_eq!(rows("worker_service_pricings"), Some(11));
    assert_eq!(rows("worker_skills"), Some(3));
    Ok(())
}

async fn assert_mapped_values(pool: &PgPool) -> TestResult {
    let phone: String = sqlx::query_scalar("SELECT phone FROM users WHERE id = 11")
        .fetch_one(pool)
        .await?;
    assert_eq!(phone, legacy::accounts::placeholder_phone(11));
    let email: String = sqlx::query_scalar("SELECT email::text FROM users WHERE id = 12")
        .fetch_one(pool)
        .await?;
    assert_eq!(email, "telepon.ganda@example.com");
    let agency_bank: Option<i64> =
        sqlx::query_scalar("SELECT primary_bank_account_id FROM agencies WHERE id = 1")
            .fetch_one(pool)
            .await?;
    assert_eq!(agency_bank, Some(3));
    let min_price: i64 =
        sqlx::query_scalar("SELECT min_price_idr FROM workers WHERE public_id = 'WRK0003'")
            .fetch_one(pool)
            .await?;
    assert_eq!(min_price, 150_000);
    let generated: String = sqlx::query_scalar("SELECT public_id FROM workers WHERE id = 10")
        .fetch_one(pool)
        .await?;
    assert_eq!(generated.len(), domain::worker::PUBLIC_ID_LENGTH);
    let next_id: i64 = sqlx::query_scalar(
        "INSERT INTO locations (city, slug) VALUES ('Serang', 'serang') RETURNING id",
    )
    .fetch_one(pool)
    .await?;
    assert_eq!(next_id, 11);
    Ok(())
}

async fn assert_app_serves_imported_data(pool: PgPool, target_root: &Path) -> TestResult {
    let storage = target_root.to_path_buf();
    let mut app = TestApp::with_config(pool.clone(), |config| config.storage_dir = storage).await?;
    let login = app.login("anwar@example.com", "anwar@example.com").await?;
    assert_eq!(login.status, StatusCode::SEE_OTHER);
    assert_ne!(login.location(), Some("/login"));
    let rehashed: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE email = 'anwar@example.com'")
            .fetch_one(&pool)
            .await?;
    assert!(rehashed.starts_with("$argon2"));

    let worker = app.get("/worker/WRK0001").await?;
    assert_eq!(worker.status, StatusCode::OK);
    assert!(worker.body.contains("Siti Demina"));
    let photo: String =
        sqlx::query_scalar("SELECT photo_path FROM workers WHERE public_id = 'WRK0001'")
            .fetch_one(&pool)
            .await?;
    let served = app.get(&format!("/media/{photo}")).await?;
    assert_eq!(served.status, StatusCode::OK);
    Ok(())
}
