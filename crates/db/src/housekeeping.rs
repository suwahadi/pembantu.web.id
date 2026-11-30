use sqlx::PgPool;

use crate::email_queue::EMAIL_QUEUE;
use crate::error::DbError;

pub const TOKEN_RETENTION_DAYS: i32 = 7;
pub const EMAIL_JOB_RETENTION_DAYS: i32 = 30;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Purged {
    pub tokens: u64,
    pub email_jobs: u64,
}

impl Purged {
    pub fn total(self) -> u64 {
        self.tokens + self.email_jobs
    }
}

pub async fn purge(pool: &PgPool) -> Result<Purged, DbError> {
    let tokens = sqlx::query!(
        "DELETE FROM account_tokens
         WHERE COALESCE(used_at, expires_at) < now() - make_interval(days => $1)",
        TOKEN_RETENTION_DAYS
    )
    .execute(pool)
    .await?
    .rows_affected();
    let email_jobs = sqlx::query!(
        "DELETE FROM jobs WHERE queue = $1 AND done_at < now() - make_interval(days => $2)",
        EMAIL_QUEUE,
        EMAIL_JOB_RETENTION_DAYS
    )
    .execute(pool)
    .await?
    .rows_affected();
    Ok(Purged { tokens, email_jobs })
}
