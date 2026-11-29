use sqlx::PgPool;

use crate::error::DbError;

#[derive(Debug, Clone, Copy, Default)]
pub struct AdminOverview {
    pub total_users: i64,
    pub visitors: i64,
    pub agencies: i64,
    pub agencies_pending: i64,
    pub workers_pending: i64,
}

pub async fn admin_overview(pool: &PgPool) -> Result<AdminOverview, DbError> {
    let row = sqlx::query_as!(
        AdminOverview,
        r#"SELECT
             (SELECT count(*) FROM users) AS "total_users!",
             (SELECT count(*) FROM user_roles ur JOIN roles r ON r.id = ur.role_id WHERE r.code = 'visitor') AS "visitors!",
             (SELECT count(*) FROM agencies) AS "agencies!",
             (SELECT count(*) FROM agencies WHERE verification_status = 'unverified') AS "agencies_pending!",
             (SELECT count(*) FROM workers WHERE verification_status = 'unverified') AS "workers_pending!""#
    )
    .fetch_one(pool)
    .await?;
    Ok(row)
}
