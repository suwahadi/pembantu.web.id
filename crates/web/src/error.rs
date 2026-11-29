use askama::Template;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Db(#[from] db::DbError),
    #[error(transparent)]
    Session(#[from] tower_sessions::session::Error),
    #[error(transparent)]
    Template(#[from] askama::Error),
    #[error(transparent)]
    Hash(#[from] domain::password::HashError),
    #[error(transparent)]
    Blocking(#[from] tokio::task::JoinError),
    #[error("data user tidak ditemukan")]
    MissingUser,
    #[error("session layer tidak terpasang")]
    MissingSession,
    #[error("gagal menyimpan file: {0}")]
    Storage(std::io::Error),
    #[error("{0}")]
    Unexpected(String),
}

#[derive(Template)]
#[template(path = "errors/status.html")]
pub struct StatusPage {
    pub code: u16,
    pub title: &'static str,
    pub message: &'static str,
}

impl StatusPage {
    pub fn not_found() -> Self {
        Self {
            code: StatusCode::NOT_FOUND.as_u16(),
            title: "Halaman tidak ditemukan",
            message: "Halaman yang Anda cari tidak tersedia atau sudah dipindahkan.",
        }
    }

    pub fn bad_request() -> Self {
        Self {
            code: StatusCode::BAD_REQUEST.as_u16(),
            title: "Permintaan tidak valid",
            message: "Data yang dikirim tidak dapat diproses. Silakan ulangi dari halaman sebelumnya.",
        }
    }

    pub fn forbidden() -> Self {
        Self {
            code: StatusCode::FORBIDDEN.as_u16(),
            title: "Akses ditolak",
            message: "Anda tidak memiliki izin untuk membuka halaman ini.",
        }
    }

    pub fn server_error() -> Self {
        Self {
            code: StatusCode::INTERNAL_SERVER_ERROR.as_u16(),
            title: "Terjadi kesalahan",
            message: "Maaf, terjadi kesalahan pada server. Silakan coba beberapa saat lagi.",
        }
    }

    fn status(&self) -> StatusCode {
        StatusCode::from_u16(self.code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

impl IntoResponse for StatusPage {
    fn into_response(self) -> Response {
        let status = self.status();
        match self.render() {
            Ok(body) => (status, Html(body)).into_response(),
            Err(_) => (status, self.title).into_response(),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        tracing::error!(error = %self, "permintaan gagal diproses");
        StatusPage::server_error().into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;
