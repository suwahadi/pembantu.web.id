use sqlx::PgPool;

use crate::error::DbError;

#[derive(Debug, Clone)]
pub struct AgencySummary {
    pub company_name: String,
    pub verification_status: String,
    pub worker_count: i64,
}

impl AgencySummary {
    pub fn verification_label(&self) -> &'static str {
        match self.verification_status.as_str() {
            "verified" => "Terverifikasi",
            "rejected" => "Ditolak",
            _ => "Menunggu verifikasi",
        }
    }

    pub fn is_verified(&self) -> bool {
        self.verification_status == "verified"
    }
}

pub async fn find_summary_by_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<AgencySummary>, DbError> {
    let row = sqlx::query_as!(
        AgencySummary,
        r#"SELECT a.company_name, a.verification_status,
                  (SELECT count(*) FROM workers w WHERE w.agency_id = a.id) AS "worker_count!"
           FROM agencies a WHERE a.user_id = $1"#,
        user_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}
