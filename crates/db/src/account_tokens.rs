use domain::account_token::TokenPurpose;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::error::DbError;

const USER_ENTITY: &str = "user";
const ACTOR_ROLE: &str = "user";

#[derive(Debug, Clone)]
pub struct TokenRecipient {
    pub user_id: i64,
    pub name: String,
    pub email: String,
}

pub async fn active_user_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<TokenRecipient>, DbError> {
    let row = sqlx::query_as!(
        TokenRecipient,
        r#"SELECT id AS user_id, name, email::text AS "email!"
           FROM users WHERE email = $1::text AND status = 'active'"#,
        email
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn issue(
    pool: &PgPool,
    user_id: i64,
    purpose: TokenPurpose,
    token_hash: &str,
) -> Result<(), DbError> {
    let mut tx = pool.begin().await?;
    sqlx::query!(
        "DELETE FROM account_tokens WHERE user_id = $1 AND purpose = $2 AND used_at IS NULL",
        user_id,
        purpose.code()
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO account_tokens (user_id, purpose, token_hash, expires_at)
         VALUES ($1, $2, $3, now() + make_interval(mins => $4))",
        user_id,
        purpose.code(),
        token_hash,
        i32::try_from(purpose.ttl_minutes()).unwrap_or(i32::MAX)
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn is_usable(
    pool: &PgPool,
    purpose: TokenPurpose,
    token_hash: &str,
) -> Result<bool, DbError> {
    let usable = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM account_tokens t JOIN users u ON u.id = t.user_id
               WHERE t.token_hash = $1 AND t.purpose = $2 AND t.used_at IS NULL
                 AND t.expires_at > now() AND u.status = 'active'
           ) AS "usable!""#,
        token_hash,
        purpose.code()
    )
    .fetch_one(pool)
    .await?;
    Ok(usable)
}

pub async fn reset_password(
    pool: &PgPool,
    token_hash: &str,
    password_hash: &str,
) -> Result<Option<i64>, DbError> {
    let mut tx = pool.begin().await?;
    let Some(user_id) = consume(&mut tx, TokenPurpose::PasswordReset, token_hash).await? else {
        return Ok(None);
    };
    sqlx::query!(
        "UPDATE users SET password_hash = $2, auth_version = auth_version + 1 WHERE id = $1",
        user_id,
        password_hash
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM account_tokens WHERE user_id = $1 AND purpose = $2 AND used_at IS NULL",
        user_id,
        TokenPurpose::PasswordReset.code()
    )
    .execute(&mut *tx)
    .await?;
    record(&mut tx, user_id, "user.password_reset").await?;
    tx.commit().await?;
    Ok(Some(user_id))
}

pub async fn verify_email(pool: &PgPool, token_hash: &str) -> Result<Option<i64>, DbError> {
    let mut tx = pool.begin().await?;
    let Some(user_id) = consume(&mut tx, TokenPurpose::EmailVerification, token_hash).await? else {
        return Ok(None);
    };
    sqlx::query!(
        "UPDATE users SET email_verified_at = COALESCE(email_verified_at, now()) WHERE id = $1",
        user_id
    )
    .execute(&mut *tx)
    .await?;
    record(&mut tx, user_id, "user.email_verified").await?;
    tx.commit().await?;
    Ok(Some(user_id))
}

async fn consume(
    tx: &mut Transaction<'_, Postgres>,
    purpose: TokenPurpose,
    token_hash: &str,
) -> Result<Option<i64>, DbError> {
    let user_id = sqlx::query_scalar!(
        "UPDATE account_tokens t SET used_at = now()
         FROM users u
         WHERE t.token_hash = $1 AND t.purpose = $2 AND t.used_at IS NULL
           AND t.expires_at > now() AND u.id = t.user_id AND u.status = 'active'
         RETURNING t.user_id",
        token_hash,
        purpose.code()
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(user_id)
}

async fn record(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    action: &str,
) -> Result<(), DbError> {
    audit::record(
        &mut **tx,
        AuditEntry {
            action,
            entity_type: USER_ENTITY,
            entity_id: user_id,
            actor_user_id: Some(user_id),
            actor_role: Some(ACTOR_ROLE),
            before: None,
            after: None,
        },
    )
    .await?;
    Ok(())
}
