use domain::role::Role;
use sqlx::PgPool;

use crate::error::DbError;
use crate::notifications::NotificationRow;

pub const EMAIL_QUEUE: &str = "email";
pub const NOTIFICATION_EMAIL_KIND: &str = "notification_email";
const STALE_LOCK_MINUTES: i32 = 10;

#[derive(Debug, Clone)]
pub struct EmailJob {
    pub id: i64,
    pub notification_id: Option<String>,
    pub attempts: i32,
    pub max_attempts: i32,
}

impl EmailJob {
    pub fn is_last_attempt(&self) -> bool {
        self.attempts >= self.max_attempts
    }
}

#[derive(Debug, Clone)]
pub struct EmailRecipient {
    pub notification: NotificationRow,
    pub email: String,
    pub name: String,
    pub roles: Vec<Role>,
}

pub async fn claim_due(pool: &PgPool, worker: &str, limit: i64) -> Result<Vec<EmailJob>, DbError> {
    let rows = sqlx::query_as!(
        EmailJob,
        r#"UPDATE jobs SET locked_at = now(), locked_by = $1, attempts = attempts + 1
           WHERE id IN (
               SELECT id FROM jobs
               WHERE queue = $2 AND done_at IS NULL AND run_at <= now() AND attempts < max_attempts
                 AND (locked_at IS NULL OR locked_at < now() - make_interval(mins => $3))
               ORDER BY id LIMIT $4
               FOR UPDATE SKIP LOCKED
           )
           RETURNING id, payload->>'notification_id' AS notification_id, attempts, max_attempts"#,
        worker,
        EMAIL_QUEUE,
        STALE_LOCK_MINUTES,
        limit
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn recipient(
    pool: &PgPool,
    notification_id: &str,
) -> Result<Option<EmailRecipient>, DbError> {
    let row = sqlx::query!(
        r#"SELECT n.id::text AS "id!", n.kind, n.data, n.read_at, n.created_at, u.email::text AS "email!", u.name,
                  COALESCE(array_agg(r.code) FILTER (WHERE r.code IS NOT NULL), '{}') AS "roles!"
           FROM notifications n
           JOIN users u ON u.id = n.user_id
           LEFT JOIN user_roles ur ON ur.user_id = u.id
           LEFT JOIN roles r ON r.id = ur.role_id
           WHERE n.id::text = $1 AND u.status = 'active'
           GROUP BY n.id, u.id"#,
        notification_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| EmailRecipient {
        notification: NotificationRow {
            id: row.id,
            kind: row.kind,
            data: row.data,
            read_at: row.read_at,
            created_at: row.created_at,
        },
        email: row.email,
        name: row.name,
        roles: row
            .roles
            .iter()
            .filter_map(|code| code.parse().ok())
            .collect(),
    }))
}

pub async fn complete(pool: &PgPool, id: i64) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE jobs SET done_at = now(), locked_at = NULL, last_error = NULL WHERE id = $1",
        id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn skip(pool: &PgPool, id: i64, reason: &str) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE jobs SET done_at = now(), locked_at = NULL, last_error = $2 WHERE id = $1",
        id,
        reason
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn retry_later(
    pool: &PgPool,
    job: &EmailJob,
    error: &str,
    delay_seconds: i32,
) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE jobs SET locked_at = NULL, last_error = $2, run_at = now() + make_interval(secs => $3),
                done_at = CASE WHEN attempts >= max_attempts THEN now() ELSE NULL END
         WHERE id = $1",
        job.id,
        error,
        f64::from(delay_seconds)
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Copy, Default)]
pub struct QueueStats {
    pub pending: i64,
    pub sent: i64,
    pub failed: i64,
}

pub async fn stats(pool: &PgPool) -> Result<QueueStats, DbError> {
    let row = sqlx::query!(
        r#"SELECT
             count(*) FILTER (WHERE done_at IS NULL) AS "pending!",
             count(*) FILTER (WHERE done_at > now() - make_interval(days => $2) AND last_error IS NULL) AS "sent!",
             count(*) FILTER (WHERE done_at > now() - make_interval(days => $2) AND last_error IS NOT NULL) AS "failed!"
           FROM jobs WHERE queue = $1"#,
        EMAIL_QUEUE,
        crate::housekeeping::EMAIL_JOB_RETENTION_DAYS
    )
    .fetch_one(pool)
    .await?;
    Ok(QueueStats {
        pending: row.pending,
        sent: row.sent,
        failed: row.failed,
    })
}
