use serde_json::Value;
use sqlx::{Postgres, Transaction};

pub async fn notify(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    kind: &str,
    data: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "WITH inserted AS (
             INSERT INTO notifications (user_id, kind, data) VALUES ($1, $2, $3) RETURNING id
         )
         INSERT INTO jobs (queue, kind, payload)
         SELECT $4, $5, jsonb_build_object('notification_id', id) FROM inserted",
        user_id,
        kind,
        data,
        crate::email_queue::EMAIL_QUEUE,
        crate::email_queue::NOTIFICATION_EMAIL_KIND
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn notify_admins(
    tx: &mut Transaction<'_, Postgres>,
    kind: &str,
    data: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "WITH inserted AS (
             INSERT INTO notifications (user_id, kind, data)
             SELECT ur.user_id, $1, $2 FROM user_roles ur JOIN roles r ON r.id = ur.role_id WHERE r.code = 'admin'
             RETURNING id
         )
         INSERT INTO jobs (queue, kind, payload)
         SELECT $3, $4, jsonb_build_object('notification_id', id) FROM inserted",
        kind,
        data,
        crate::email_queue::EMAIL_QUEUE,
        crate::email_queue::NOTIFICATION_EMAIL_KIND
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub const VERIFICATION_PENDING: &str = "verification_pending";
const DEDUPE_KEY: &str = "key";
const PENDING_DEDUPE_HOURS: i32 = 24;

pub async fn notify_admins_pending(
    tx: &mut Transaction<'_, Postgres>,
    entity: &str,
    entity_id: i64,
    name: &str,
) -> Result<(), sqlx::Error> {
    let key = format!("{entity}:{entity_id}");
    let recent = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM notifications
               WHERE kind = $1 AND data ->> $2 = $3 AND created_at > now() - make_interval(hours => $4)
           ) AS "recent!""#,
        VERIFICATION_PENDING,
        DEDUPE_KEY,
        key,
        PENDING_DEDUPE_HOURS
    )
    .fetch_one(&mut **tx)
    .await?;
    if recent {
        return Ok(());
    }
    let data = serde_json::json!({ "entity": entity, "name": name, DEDUPE_KEY: key });
    notify_admins(tx, VERIFICATION_PENDING, data).await
}

#[derive(Debug, Clone)]
pub struct NotificationRow {
    pub id: String,
    pub kind: String,
    pub data: Value,
    pub read_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl NotificationRow {
    pub fn is_unread(&self) -> bool {
        self.read_at.is_none()
    }

    pub fn text(&self, key: &str) -> Option<String> {
        self.data
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    pub fn number(&self, key: &str) -> Option<i64> {
        self.data.get(key).and_then(Value::as_i64)
    }
}

const PAGE_LIMIT: i64 = 50;

pub async fn unread_count(pool: &sqlx::PgPool, user_id: i64) -> Result<i64, crate::DbError> {
    let count = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM notifications WHERE user_id = $1 AND read_at IS NULL"#,
        user_id
    )
    .fetch_one(pool)
    .await?;
    Ok(count)
}

pub async fn recent(
    pool: &sqlx::PgPool,
    user_id: i64,
) -> Result<Vec<NotificationRow>, crate::DbError> {
    let rows = sqlx::query_as!(
        NotificationRow,
        r#"SELECT id::text AS "id!", kind, data, read_at, created_at FROM notifications
           WHERE user_id = $1 ORDER BY created_at DESC LIMIT $2"#,
        user_id,
        PAGE_LIMIT
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn mark_all_read(pool: &sqlx::PgPool, user_id: i64) -> Result<(), crate::DbError> {
    sqlx::query!(
        "UPDATE notifications SET read_at = now() WHERE user_id = $1 AND read_at IS NULL",
        user_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn admins_alerted_since(
    pool: &sqlx::PgPool,
    kind: &str,
    hours: i32,
) -> Result<bool, crate::DbError> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM notifications WHERE kind = $1 AND created_at > now() - make_interval(hours => $2)) AS "exists!""#,
        kind,
        hours
    )
    .fetch_one(pool)
    .await?;
    Ok(exists)
}

pub async fn alert_admins(
    pool: &sqlx::PgPool,
    kind: &str,
    data: Value,
) -> Result<(), crate::DbError> {
    let mut tx = pool.begin().await?;
    notify_admins(&mut tx, kind, data).await?;
    tx.commit().await?;
    Ok(())
}
