use std::collections::HashSet;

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

pub async fn referenced_files(
    pool: &PgPool,
    image_setting_keys: &[String],
) -> Result<HashSet<String>, DbError> {
    let paths = sqlx::query_scalar!(
        r#"SELECT photo_path AS "path!" FROM workers WHERE photo_path IS NOT NULL
           UNION SELECT file_path FROM worker_documents
           UNION SELECT file_path FROM dispute_evidences
           UNION SELECT proof_file_path FROM refunds WHERE proof_file_path IS NOT NULL
           UNION SELECT proof_file_path FROM payouts WHERE proof_file_path IS NOT NULL
           UNION SELECT photo_path FROM testimonials WHERE photo_path IS NOT NULL
           UNION SELECT value FROM settings WHERE key = ANY($1)"#,
        image_setting_keys
    )
    .fetch_all(pool)
    .await?;
    Ok(paths.into_iter().collect())
}
