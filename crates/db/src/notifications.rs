use serde_json::Value;
use sqlx::{Postgres, Transaction};

pub async fn notify(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    kind: &str,
    data: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO notifications (user_id, kind, data) VALUES ($1, $2, $3)",
        user_id,
        kind,
        data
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
        "INSERT INTO notifications (user_id, kind, data)
         SELECT ur.user_id, $1, $2 FROM user_roles ur JOIN roles r ON r.id = ur.role_id WHERE r.code = 'admin'",
        kind,
        data
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}
