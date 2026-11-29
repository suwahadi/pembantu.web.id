use serde_json::{Map, Value};
use sqlx::PgPool;

use crate::audit::{self, AuditEntry};
use crate::error::DbError;

const ENTITY_TYPE: &str = "settings";
const ACTION_UPDATED: &str = "settings.updated";
const ADMIN_ROLE: &str = "admin";
const SECRET_MARKER: &str = "(rahasia diubah)";
const CLEARED_MARKER: &str = "(dikosongkan)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSetting {
    pub key: String,
    pub value: String,
    pub is_secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingWrite {
    pub key: &'static str,
    pub value: Option<String>,
    pub is_secret: bool,
}

pub async fn load_all(pool: &PgPool) -> Result<Vec<StoredSetting>, DbError> {
    let rows = sqlx::query_as!(
        StoredSetting,
        "SELECT key, value, is_secret FROM settings ORDER BY key"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn save(
    pool: &PgPool,
    actor_id: i64,
    group: &str,
    writes: &[SettingWrite],
) -> Result<(), DbError> {
    let mut tx = pool.begin().await?;
    for write in writes {
        match &write.value {
            Some(value) => {
                sqlx::query!(
                    "INSERT INTO settings (key, value, is_secret, updated_by, updated_at)
                     VALUES ($1, $2, $3, $4, now())
                     ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, is_secret = EXCLUDED.is_secret,
                         updated_by = EXCLUDED.updated_by, updated_at = now()",
                    write.key,
                    value,
                    write.is_secret,
                    actor_id
                )
                .execute(&mut *tx)
                .await?;
            }
            None => {
                sqlx::query!("DELETE FROM settings WHERE key = $1", write.key)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    audit::record(
        &mut *tx,
        AuditEntry {
            action: ACTION_UPDATED,
            entity_type: ENTITY_TYPE,
            entity_id: 0,
            actor_user_id: Some(actor_id),
            actor_role: Some(ADMIN_ROLE),
            before: None,
            after: Some(audit_payload(group, writes)),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

fn audit_payload(group: &str, writes: &[SettingWrite]) -> Value {
    let changes: Map<String, Value> = writes
        .iter()
        .map(|write| {
            let shown = match (&write.value, write.is_secret) {
                (None, _) => CLEARED_MARKER.to_owned(),
                (Some(_), true) => SECRET_MARKER.to_owned(),
                (Some(value), false) => value.clone(),
            };
            (write.key.to_owned(), Value::String(shown))
        })
        .collect();
    serde_json::json!({ "group": group, "changes": changes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_never_contains_secret_values() {
        let writes = [
            SettingWrite {
                key: "email.api_key",
                value: Some("xkeysib-rahasia".to_owned()),
                is_secret: true,
            },
            SettingWrite {
                key: "site.name",
                value: Some("Pembantu".to_owned()),
                is_secret: false,
            },
            SettingWrite {
                key: "site.slogan",
                value: None,
                is_secret: false,
            },
        ];
        let payload = audit_payload("general", &writes).to_string();
        assert!(!payload.contains("xkeysib"));
        assert!(payload.contains(SECRET_MARKER));
        assert!(payload.contains(CLEARED_MARKER));
        assert!(payload.contains("Pembantu"));
    }
}
