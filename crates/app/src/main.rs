use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand};
use db::users::UniqueFieldError;
use domain::role::Role;
use tokio::net::TcpListener;
use tower_sessions::session_store::ExpiredDeletion;
use tracing_subscriber::EnvFilter;
use web::config::Environment;
use web::{AppConfig, AppState};

const DEFAULT_LOG_FILTER: &str = "info,tower_http=info,sqlx=warn";
const SESSION_CLEANUP_INTERVAL: Duration = Duration::from_secs(3600);
const DEFAULT_ADMIN_NAME: &str = "Administrator";
const DEMO_PASSWORD: &str = "demo12345";

#[derive(Debug, Parser)]
#[command(name = "pembantu", version, about = "Server aplikasi Pembantu.web.id")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Serve,
    Migrate,
    Seed {
        #[arg(
            long,
            help = "Tambahkan agency dan tenaga kerja contoh untuk pengembangan"
        )]
        demo: bool,
    },
    ImportLegacy {
        #[arg(long, help = "URL database PostgreSQL aplikasi Laravel lama")]
        source: String,
        #[arg(long, help = "Folder storage/app/public milik aplikasi Laravel lama")]
        legacy_storage: Option<PathBuf>,
        #[arg(long, help = "Periksa dan tampilkan laporan tanpa menulis data")]
        dry_run: bool,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let cli = Cli::parse();
    let config = AppConfig::from_env().context("konfigurasi tidak valid")?;
    init_tracing(config.environment);
    match cli.command {
        Command::Serve => serve(config).await,
        Command::Migrate => migrate(&config).await,
        Command::Seed { demo } => seed(&config, demo).await,
        Command::ImportLegacy {
            source,
            legacy_storage,
            dry_run,
        } => {
            let options = legacy::ImportOptions {
                source_url: source,
                legacy_storage,
                target_storage: config.storage_dir.clone(),
                dry_run,
            };
            import_legacy(&config, &options).await
        }
    }
}

fn init_tracing(environment: Environment) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    match environment {
        Environment::Production => builder.json().init(),
        Environment::Development => builder.init(),
    }
}

async fn serve(config: AppConfig) -> anyhow::Result<()> {
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await.context("migrasi database gagal")?;
    let store = web::session_store(pool.clone())?;
    tokio::spawn(clean_expired_sessions(store.clone()));
    let bind_addr = config.bind_addr;
    let state = AppState::new(pool, config)?;
    web::jobs::spawn(state.clone());
    let router = web::build_router(state, store);
    let listener = TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("tidak dapat membuka {bind_addr}"))?;
    tracing::info!(%bind_addr, "server berjalan");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    tracing::info!("server berhenti");
    Ok(())
}

async fn clean_expired_sessions(store: tower_sessions_sqlx_store::PostgresStore) {
    if let Err(error) = store
        .continuously_delete_expired(SESSION_CLEANUP_INTERVAL)
        .await
    {
        tracing::error!(%error, "pembersihan session kedaluwarsa berhenti");
    }
}

async fn migrate(config: &AppConfig) -> anyhow::Result<()> {
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    tracing::info!("migrasi selesai");
    Ok(())
}

async fn seed(config: &AppConfig, demo: bool) -> anyhow::Result<()> {
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    db::seed::master_data(&pool).await?;
    tracing::info!("master data tersimpan");
    seed_admin(&pool).await?;
    if demo {
        seed_demo(&pool).await?;
    }
    Ok(())
}

async fn import_legacy(config: &AppConfig, options: &legacy::ImportOptions) -> anyhow::Result<()> {
    let pool = db::connect(&config.database_url).await?;
    db::migrate(&pool).await?;
    let report = legacy::run(&pool, options).await?;
    println!("{report}");
    anyhow::ensure!(!report.is_blocked(), "import dibatalkan");
    Ok(())
}

async fn seed_demo(pool: &db::PgPool) -> anyhow::Result<()> {
    let password_hash = domain::password::hash(DEMO_PASSWORD)?;
    if db::seed::demo_data(pool, &password_hash).await? {
        tracing::info!(
            email = "agency@demo.pembantu.web.id",
            password = DEMO_PASSWORD,
            "data demo dibuat"
        );
    } else {
        tracing::info!("data demo sudah ada, dilewati");
    }
    Ok(())
}

async fn seed_admin(pool: &db::PgPool) -> anyhow::Result<()> {
    let (Ok(email), Ok(password), Ok(phone)) = (
        std::env::var("ADMIN_EMAIL"),
        std::env::var("ADMIN_PASSWORD"),
        std::env::var("ADMIN_PHONE"),
    ) else {
        tracing::info!(
            "ADMIN_EMAIL, ADMIN_PASSWORD, atau ADMIN_PHONE kosong, akun admin tidak dibuat"
        );
        return Ok(());
    };
    let name = std::env::var("ADMIN_NAME").unwrap_or_else(|_| DEFAULT_ADMIN_NAME.to_owned());
    let password_hash = domain::password::hash(&password)?;
    let email = email.trim().to_lowercase();
    match db::users::create_with_role(
        pool,
        &name,
        &email,
        phone.trim(),
        &password_hash,
        Role::Admin,
    )
    .await
    {
        Ok(_) => tracing::info!(%email, "akun admin dibuat"),
        Err(UniqueFieldError::EmailTaken | UniqueFieldError::PhoneTaken) => {
            tracing::info!(%email, "akun admin sudah ada, dilewati");
        }
        Err(UniqueFieldError::Db(error)) => return Err(error.into()),
    }
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "gagal memasang handler Ctrl+C");
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => tracing::error!(%error, "gagal memasang handler SIGTERM"),
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
