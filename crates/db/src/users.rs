use chrono::{DateTime, Utc};
use domain::account::{ProfileUpdate, Registration};
use domain::role::Role;
use sqlx::{PgPool, Postgres, Transaction};

use crate::error::{DbError, violated_constraint};

const EMAIL_CONSTRAINT: &str = "users_email_key";
const PHONE_CONSTRAINT: &str = "users_phone_key";

#[derive(Debug, thiserror::Error)]
pub enum UniqueFieldError {
    #[error("email sudah terdaftar")]
    EmailTaken,
    #[error("nomor telepon sudah terdaftar")]
    PhoneTaken,
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for UniqueFieldError {
    fn from(error: sqlx::Error) -> Self {
        match violated_constraint(&error) {
            Some(EMAIL_CONSTRAINT) => Self::EmailTaken,
            Some(PHONE_CONSTRAINT) => Self::PhoneTaken,
            _ => Self::Db(DbError::Sqlx(error)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Credentials {
    pub user_id: i64,
    pub password_hash: String,
    pub is_active: bool,
    pub auth_version: i32,
}

#[derive(Debug, Clone)]
pub struct SessionUser {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub roles: Vec<Role>,
    pub onboarded_at: Option<DateTime<Utc>>,
    pub email_verified: bool,
    pub auth_version: i32,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: Option<String>,
}

pub async fn find_credentials(pool: &PgPool, email: &str) -> Result<Option<Credentials>, DbError> {
    let row = sqlx::query!(
        r#"SELECT id, password_hash, status = 'active' AS "is_active!", auth_version
           FROM users WHERE email = $1::text"#,
        email
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| Credentials {
        user_id: row.id,
        password_hash: row.password_hash,
        is_active: row.is_active,
        auth_version: row.auth_version,
    }))
}

pub async fn find_session_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<SessionUser>, DbError> {
    let row = sqlx::query!(
        r#"SELECT u.id, u.name, u.email::text AS "email!", u.onboarded_at,
                  u.email_verified_at IS NOT NULL AS "email_verified!", u.auth_version,
                  COALESCE(array_agg(r.code ORDER BY r.code) FILTER (WHERE r.code IS NOT NULL), '{}') AS "roles!"
           FROM users u
           LEFT JOIN user_roles ur ON ur.user_id = u.id
           LEFT JOIN roles r ON r.id = ur.role_id
           WHERE u.id = $1 AND u.status = 'active'
           GROUP BY u.id"#,
        user_id
    )
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let roles = row
        .roles
        .iter()
        .map(|code| code.parse::<Role>())
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(SessionUser {
        id: row.id,
        name: row.name,
        email: row.email,
        roles,
        onboarded_at: row.onboarded_at,
        email_verified: row.email_verified,
        auth_version: row.auth_version,
    }))
}

pub async fn register(
    pool: &PgPool,
    registration: &Registration,
    password_hash: &str,
) -> Result<i64, UniqueFieldError> {
    let mut tx = pool.begin().await?;
    let user_id = insert_user(&mut tx, registration, password_hash).await?;
    assign_role(&mut tx, user_id, registration.role).await?;
    if registration.role == Role::Agency {
        insert_agency_profile(&mut tx, user_id, registration).await?;
    }
    tx.commit().await?;
    Ok(user_id)
}

pub async fn create_with_role(
    pool: &PgPool,
    name: &str,
    email: &str,
    phone: &str,
    password_hash: &str,
    role: Role,
) -> Result<i64, UniqueFieldError> {
    let mut tx = pool.begin().await?;
    let user_id = sqlx::query_scalar!(
        r#"INSERT INTO users (name, email, phone, password_hash, onboarded_at)
           VALUES ($1, $2::text, $3, $4, now()) RETURNING id"#,
        name,
        email,
        phone,
        password_hash
    )
    .fetch_one(&mut *tx)
    .await?;
    assign_role(&mut tx, user_id, role).await?;
    tx.commit().await?;
    Ok(user_id)
}

async fn insert_user(
    tx: &mut Transaction<'_, Postgres>,
    registration: &Registration,
    password_hash: &str,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"INSERT INTO users (name, email, phone, password_hash, email_verified_at)
           VALUES ($1, $2::text, $3, $4, NULL) RETURNING id"#,
        registration.name,
        registration.email,
        registration.phone,
        password_hash
    )
    .fetch_one(&mut **tx)
    .await
}

pub async fn assign_role(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    role: Role,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO user_roles (user_id, role_id)
           SELECT $1, id FROM roles WHERE code = $2
           ON CONFLICT DO NOTHING"#,
        user_id,
        role.code()
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_agency_profile(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    registration: &Registration,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO agencies (user_id, company_name, phone) VALUES ($1, $2, $3)",
        user_id,
        registration.name,
        registration.phone
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn record_login(pool: &PgPool, user_id: i64) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE users SET last_login_at = now() WHERE id = $1",
        user_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn update_password_hash(
    pool: &PgPool,
    user_id: i64,
    password_hash: &str,
) -> Result<i32, DbError> {
    let version = sqlx::query_scalar!(
        "UPDATE users SET password_hash = $2, auth_version = auth_version + 1 WHERE id = $1 RETURNING auth_version",
        user_id,
        password_hash
    )
    .fetch_one(pool)
    .await?;
    Ok(version)
}

pub async fn rehash_password(
    pool: &PgPool,
    user_id: i64,
    password_hash: &str,
) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE users SET password_hash = $2 WHERE id = $1",
        user_id,
        password_hash
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find_password_hash(pool: &PgPool, user_id: i64) -> Result<Option<String>, DbError> {
    let hash = sqlx::query_scalar!("SELECT password_hash FROM users WHERE id = $1", user_id)
        .fetch_optional(pool)
        .await?;
    Ok(hash)
}

pub async fn mark_onboarded(pool: &PgPool, user_id: i64) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE users SET onboarded_at = COALESCE(onboarded_at, now()) WHERE id = $1",
        user_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find_profile(pool: &PgPool, user_id: i64) -> Result<Option<Profile>, DbError> {
    let row = sqlx::query!(
        r#"SELECT name, email::text AS "email!", phone, address FROM users WHERE id = $1"#,
        user_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| Profile {
        name: row.name,
        email: row.email,
        phone: row.phone,
        address: row.address,
    }))
}

pub async fn update_profile(
    pool: &PgPool,
    user_id: i64,
    update: &ProfileUpdate,
) -> Result<(), UniqueFieldError> {
    sqlx::query!(
        "UPDATE users SET name = $2, email = $3::text, phone = $4, address = $5 WHERE id = $1",
        user_id,
        update.name,
        update.email,
        update.phone,
        update.address
    )
    .execute(pool)
    .await?;
    Ok(())
}
