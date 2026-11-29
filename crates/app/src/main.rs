use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand};
use db::users::UniqueFieldError;
use domain::role::Role;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tower_sessions::session_store::ExpiredDeletion;
use tracing_subscriber::EnvFilter;
use web::config::Environment;
use web::{AppConfig, AppState};

const DEFAULT_LOG_FILTER: &str = "info,tower_http=info,sqlx=warn";
const SESSION_CLEANUP_INTERVAL: Duration = Duration::from_secs(3600);
const DEFAULT_ADMIN_NAME: &str = "Administrator";
const DEMO_PASSWORD: &str = "demo12345";
const HEALTH_REQUEST: &str =
    "GET /api/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
const HEALTHY_STATUS: &str = "200";
const HEALTHCHECK_TIMEOUT: Duration = Duration::from_secs(5);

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
    Healthcheck,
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
        Command::Healthcheck => healthcheck(config.bind_addr).await,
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
    web::content_seed::ensure_content(&pool).await?;
    let state = AppState::new(pool, config)?;
    state.load_settings().await?;
    web::jobs::spawn(state.clone());
    let router = web::build_router(state, store);
    let listener = TcpListener::bind(bind_addr)
        .await
        .with_context(|| format!("tidak dapat membuka {bind_addr}"))?;
    tracing::info!(%bind_addr, "server berjalan");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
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
    web::content_seed::ensure_content(&pool).await?;
    tracing::info!("master data dan halaman wajib tersimpan");
    seed_admin(&pool).await?;
    if demo {
        seed_demo(&pool).await?;
    }
    Ok(())
}

async fn healthcheck(bind_addr: SocketAddr) -> anyhow::Result<()> {
    let target = local_target(bind_addr);
    let probe = async {
        let mut stream = TcpStream::connect(target).await?;
        stream.write_all(HEALTH_REQUEST.as_bytes()).await?;
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await?;
        anyhow::Ok(response)
    };
    let response = tokio::time::timeout(HEALTHCHECK_TIMEOUT, probe)
        .await
        .context("health check melewati batas waktu")??;
    let status_line = String::from_utf8_lossy(&response)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    anyhow::ensure!(
        status_line.split_whitespace().nth(1) == Some(HEALTHY_STATUS),
        "aplikasi tidak sehat: {status_line}"
    );
    Ok(())
}

fn local_target(bind_addr: SocketAddr) -> SocketAddr {
    let ip = match bind_addr.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, bind_addr.port())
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
