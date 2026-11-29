use sqlx::PgPool;

use crate::error::DbError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileAccess {
    pub owner_user_id: i64,
}

pub async fn private_file_owners(
    pool: &PgPool,
    file_path: &str,
) -> Result<Vec<FileAccess>, DbError> {
    let owners = sqlx::query_scalar!(
        r#"SELECT r.payee_user_id AS "owner!" FROM refunds r WHERE r.proof_file_path = $1
           UNION
           SELECT a.user_id FROM payouts p JOIN agencies a ON a.id = p.agency_id WHERE p.proof_file_path = $1
           UNION
           SELECT e.submitted_by_user_id FROM dispute_evidences e WHERE e.file_path = $1"#,
        file_path
    )
    .fetch_all(pool)
    .await?;
    Ok(owners
        .into_iter()
        .map(|owner_user_id| FileAccess { owner_user_id })
        .collect())
}
