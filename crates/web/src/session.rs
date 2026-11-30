use serde::{Deserialize, Serialize};
use tower_sessions::{Expiry, Session};

use crate::config::AppConfig;
use crate::error::AppResult;

const USER_ID_KEY: &str = "user_id";
const AUTH_VERSION_KEY: &str = "auth_version";
const DEFAULT_AUTH_VERSION: i32 = 1;
const FLASH_KEY: &str = "flash";
const INTENDED_KEY: &str = "intended";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashKind {
    Success,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flash {
    pub kind: FlashKind,
    pub message: String,
}

impl Flash {
    pub fn is_success(&self) -> bool {
        self.kind == FlashKind::Success
    }
}

pub async fn current_user_id(session: &Session) -> AppResult<Option<i64>> {
    Ok(session.get::<i64>(USER_ID_KEY).await?)
}

pub async fn auth_version(session: &Session) -> AppResult<i32> {
    Ok(session
        .get::<i32>(AUTH_VERSION_KEY)
        .await?
        .unwrap_or(DEFAULT_AUTH_VERSION))
}

pub async fn set_auth_version(session: &Session, version: i32) -> AppResult<()> {
    session.insert(AUTH_VERSION_KEY, version).await?;
    Ok(())
}

pub async fn log_in(
    session: &Session,
    user_id: i64,
    auth_version: i32,
    remember: bool,
    config: &AppConfig,
) -> AppResult<()> {
    session.cycle_id().await?;
    session.insert(USER_ID_KEY, user_id).await?;
    session.insert(AUTH_VERSION_KEY, auth_version).await?;
    let lifetime = if remember {
        config.remember_me
    } else {
        config.session_idle
    };
    if let Ok(duration) = time::Duration::try_from(lifetime) {
        session.set_expiry(Some(Expiry::OnInactivity(duration)));
    }
    Ok(())
}

pub async fn log_out(session: &Session) -> AppResult<()> {
    session.flush().await?;
    Ok(())
}

pub async fn flash(
    session: &Session,
    kind: FlashKind,
    message: impl Into<String>,
) -> AppResult<()> {
    let flash = Flash {
        kind,
        message: message.into(),
    };
    session.insert(FLASH_KEY, flash).await?;
    Ok(())
}

pub async fn take_flash(session: &Session) -> AppResult<Option<Flash>> {
    Ok(session.remove::<Flash>(FLASH_KEY).await?)
}

pub async fn remember_intended(session: &Session, path: &str) -> AppResult<()> {
    if is_local_path(path) {
        session.insert(INTENDED_KEY, path).await?;
    }
    Ok(())
}

pub async fn take_intended(session: &Session) -> AppResult<Option<String>> {
    let intended = session.remove::<String>(INTENDED_KEY).await?;
    Ok(intended.filter(|path| is_local_path(path)))
}

fn is_local_path(path: &str) -> bool {
    path.starts_with('/') && !path.starts_with("//") && !path.contains('\\')
}

#[cfg(test)]
mod tests {
    use super::is_local_path;

    #[test]
    fn only_accepts_same_site_paths() {
        assert!(is_local_path("/pesanan"));
        assert!(!is_local_path("//evil.example"));
        assert!(!is_local_path("https://evil.example"));
        assert!(!is_local_path("/\\evil.example"));
    }
}
