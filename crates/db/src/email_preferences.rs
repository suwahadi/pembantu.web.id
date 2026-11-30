use std::collections::HashSet;

use serde_json::json;
use sqlx::PgPool;

use crate::audit::{self, AuditEntry};
use crate::error::DbError;

const AUDIT_ACTION: &str = "email_preferences.updated";
const AUDIT_ENTITY: &str = "email_preferences";
const ADMIN_ROLE: &str = "admin";

pub async fn disabled_kinds(pool: &PgPool) -> Result<HashSet<String>, DbError> {
    let kinds = sqlx::query_scalar!("SELECT kind FROM email_preferences WHERE NOT enabled")
        .fetch_all(pool)
        .await?;
    Ok(kinds.into_iter().collect())
}

pub async fn save(
    pool: &PgPool,
    actor_id: i64,
    known_kinds: &[&str],
    enabled_kinds: &HashSet<String>,
) -> Result<(), DbError> {
    let before = disabled_kinds(pool).await?;
    let mut tx = pool.begin().await?;
    for kind in known_kinds {
        sqlx::query!(
            "INSERT INTO email_preferences (kind, enabled, updated_by) VALUES ($1, $2, $3)
             ON CONFLICT (kind) DO UPDATE SET enabled = EXCLUDED.enabled, updated_by = EXCLUDED.updated_by, updated_at = now()",
            kind,
            enabled_kinds.contains(*kind),
            actor_id
        )
        .execute(&mut *tx)
        .await?;
    }
    let mut disabled: Vec<&str> = known_kinds
        .iter()
        .copied()
        .filter(|kind| !enabled_kinds.contains(*kind))
        .collect();
    disabled.sort_unstable();
    let mut previous: Vec<&String> = before.iter().collect();
    previous.sort_unstable();
    audit::record(
        &mut *tx,
        AuditEntry {
            action: AUDIT_ACTION,
            entity_type: AUDIT_ENTITY,
            entity_id: actor_id,
            actor_user_id: Some(actor_id),
            actor_role: Some(ADMIN_ROLE),
            before: Some(json!({ "disabled": previous })),
            after: Some(json!({ "disabled": disabled })),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
