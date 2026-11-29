use serde_json::Value;
use sqlx::PgExecutor;

#[derive(Debug, Clone)]
pub struct AuditEntry<'a> {
    pub action: &'a str,
    pub entity_type: &'a str,
    pub entity_id: i64,
    pub actor_user_id: Option<i64>,
    pub actor_role: Option<&'a str>,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

pub async fn record(
    executor: impl PgExecutor<'_>,
    entry: AuditEntry<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO audit_logs (action, entity_type, entity_id, actor_user_id, actor_role, before_data, after_data)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
        entry.action,
        entry.entity_type,
        entry.entity_id,
        entry.actor_user_id,
        entry.actor_role,
        entry.before,
        entry.after
    )
    .execute(executor)
    .await?;
    Ok(())
}
