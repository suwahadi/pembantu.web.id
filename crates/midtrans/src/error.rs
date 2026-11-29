#[derive(Debug, thiserror::Error)]
pub enum MidtransError {
    #[error("Midtrans belum dikonfigurasi")]
    NotConfigured,
    #[error("koneksi ke Midtrans gagal: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Midtrans menolak permintaan ({status_code}): {message}")]
    Rejected {
        status_code: String,
        message: String,
    },
    #[error("respons Midtrans tidak dapat dibaca: {0}")]
    InvalidResponse(String),
}

impl MidtransError {
    pub fn is_not_found(&self) -> bool {
        matches!(self, MidtransError::Rejected { status_code, .. } if status_code == "404")
    }
}
