use chrono::{DateTime, Utc};
use domain::account::{AdminUserDraft, UserStatus};
use domain::money::MoneyIdr;
use domain::role::Role;
use domain::status::{EscrowStatus, OrderStatus, PaymentStatus};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::audit::{self, AuditEntry};
use crate::error::DbError;
use crate::pagination::{PageRequest, Paged};
use crate::users::UniqueFieldError;

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub status: String,
    pub roles: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub last_login_at: Option<DateTime<Utc>>,
    pub email_verified: bool,
}

impl UserRow {
    pub fn role_labels(&self) -> String {
        self.roles
            .iter()
            .filter_map(|code| code.parse::<Role>().ok())
            .map(Role::label)
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn status_label(&self) -> &'static str {
        UserStatus::from_code(&self.status).map_or("-", UserStatus::label)
    }

    pub fn is_active(&self) -> bool {
        self.status == UserStatus::Active.code()
    }
}

#[derive(Debug, Clone, Default)]
pub struct UserFilter {
    pub role: Option<Role>,
    pub status: Option<UserStatus>,
    pub search: Option<String>,
    pub email_verified: Option<bool>,
}

pub async fn list_users(
    pool: &PgPool,
    filter: &UserFilter,
    request: PageRequest,
) -> Result<Paged<UserRow>, DbError> {
    let search = filter.search.as_deref().map(|value| format!("%{value}%"));
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!" FROM users u
           WHERE ($1::text IS NULL OR u.status = $1)
             AND ($2::text IS NULL OR u.name ILIKE $2 OR u.email::text ILIKE $2 OR u.phone ILIKE $2)
             AND ($3::text IS NULL OR EXISTS (
                 SELECT 1 FROM user_roles ur JOIN roles r ON r.id = ur.role_id
                 WHERE ur.user_id = u.id AND r.code = $3))
             AND ($4::bool IS NULL OR (u.email_verified_at IS NOT NULL) = $4)"#,
        filter.status.map(UserStatus::code),
        search,
        filter.role.map(Role::code),
        filter.email_verified
    )
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as!(
        UserRow,
        r#"SELECT u.id, u.name, u.email::text AS "email!", u.phone, u.status,
                  COALESCE(array_agg(r.code ORDER BY r.code) FILTER (WHERE r.code IS NOT NULL), '{}') AS "roles!",
                  u.created_at, u.last_login_at, u.email_verified_at IS NOT NULL AS "email_verified!"
           FROM users u
           LEFT JOIN user_roles ur ON ur.user_id = u.id
           LEFT JOIN roles r ON r.id = ur.role_id
           WHERE ($1::text IS NULL OR u.status = $1)
             AND ($2::text IS NULL OR u.name ILIKE $2 OR u.email::text ILIKE $2 OR u.phone ILIKE $2)
             AND ($4::bool IS NULL OR (u.email_verified_at IS NOT NULL) = $4)
           GROUP BY u.id
           HAVING ($3::text IS NULL OR $3 = ANY(array_agg(r.code)))
           ORDER BY u.created_at DESC, u.id DESC
           LIMIT $5 OFFSET $6"#,
        filter.status.map(UserStatus::code),
        search,
        filter.role.map(Role::code),
        filter.email_verified,
        request.limit(),
        request.offset()
    )
    .fetch_all(pool)
    .await?;
    Ok(Paged::new(rows, total, request))
}

pub async fn find_user(pool: &PgPool, user_id: i64) -> Result<Option<UserRow>, DbError> {
    let row = sqlx::query_as!(
        UserRow,
        r#"SELECT u.id, u.name, u.email::text AS "email!", u.phone, u.status,
                  COALESCE(array_agg(r.code ORDER BY r.code) FILTER (WHERE r.code IS NOT NULL), '{}') AS "roles!",
                  u.created_at, u.last_login_at, u.email_verified_at IS NOT NULL AS "email_verified!"
           FROM users u
           LEFT JOIN user_roles ur ON ur.user_id = u.id
           LEFT JOIN roles r ON r.id = ur.role_id
           WHERE u.id = $1
           GROUP BY u.id"#,
        user_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn mark_email_verified(
    pool: &PgPool,
    user_id: i64,
    actor_id: i64,
) -> Result<bool, DbError> {
    let mut tx = pool.begin().await?;
    let updated = sqlx::query_scalar!(
        "UPDATE users SET email_verified_at = now() WHERE id = $1 AND email_verified_at IS NULL RETURNING id",
        user_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    if updated.is_some() {
        audit::record(
            &mut *tx,
            AuditEntry {
                action: "user.email_verified_by_admin",
                entity_type: "user",
                entity_id: user_id,
                actor_user_id: Some(actor_id),
                actor_role: Some(Role::Admin.code()),
                before: None,
                after: Some(json!({ "email_verified": true })),
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(updated.is_some())
}

pub async fn create_user(
    pool: &PgPool,
    admin_user_id: i64,
    draft: &AdminUserDraft,
    password_hash: &str,
) -> Result<i64, UniqueFieldError> {
    let mut tx = pool.begin().await?;
    let user_id = sqlx::query_scalar!(
        "INSERT INTO users (name, email, phone, password_hash, status, onboarded_at)
         VALUES ($1, $2::text, $3, $4, $5, now()) RETURNING id",
        draft.name,
        draft.email,
        draft.phone,
        password_hash,
        draft.status.code()
    )
    .fetch_one(&mut *tx)
    .await?;
    sync_roles(&mut tx, user_id, draft).await?;
    record(
        &mut tx,
        "user_created_by_admin",
        user_id,
        admin_user_id,
        json!({ "email": draft.email }),
    )
    .await?;
    tx.commit().await?;
    Ok(user_id)
}

pub async fn update_user(
    pool: &PgPool,
    admin_user_id: i64,
    user_id: i64,
    draft: &AdminUserDraft,
    password_hash: Option<&str>,
) -> Result<(), UniqueFieldError> {
    let mut tx = pool.begin().await?;
    sqlx::query!(
        "UPDATE users SET name = $2, email = $3::text, phone = $4, status = $5,
                password_hash = COALESCE($6, password_hash)
         WHERE id = $1",
        user_id,
        draft.name,
        draft.email,
        draft.phone,
        draft.status.code(),
        password_hash
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM user_roles WHERE user_id = $1", user_id)
        .execute(&mut *tx)
        .await?;
    sync_roles(&mut tx, user_id, draft).await?;
    let roles: Vec<&str> = draft.roles.iter().map(|role| role.code()).collect();
    record(
        &mut tx,
        "user_updated_by_admin",
        user_id,
        admin_user_id,
        json!({ "status": draft.status.code(), "roles": roles }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn sync_roles(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i64,
    draft: &AdminUserDraft,
) -> Result<(), sqlx::Error> {
    for role in &draft.roles {
        crate::users::assign_role(tx, user_id, *role).await?;
    }
    if draft.roles.contains(&Role::Agency) {
        sqlx::query!(
            "INSERT INTO agencies (user_id, company_name, phone) VALUES ($1, $2, $3) ON CONFLICT (user_id) DO NOTHING",
            user_id,
            draft.name,
            draft.phone
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn record(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    action: &str,
    user_id: i64,
    admin_user_id: i64,
    after: Value,
) -> Result<(), sqlx::Error> {
    audit::record(
        &mut **tx,
        AuditEntry {
            action,
            entity_type: "user",
            entity_id: user_id,
            actor_user_id: Some(admin_user_id),
            actor_role: Some("admin"),
            before: None,
            after: Some(after),
        },
    )
    .await
}

#[derive(Debug, Clone)]
pub struct AdminOrderRow {
    pub code: String,
    pub status: String,
    pub visitor_name: String,
    pub agency_name: String,
    pub worker_name: String,
    pub total_idr: i64,
    pub created_at: DateTime<Utc>,
}

impl AdminOrderRow {
    pub fn total(&self) -> MoneyIdr {
        MoneyIdr::new(self.total_idr).unwrap_or_default()
    }

    pub fn status_label(&self) -> &'static str {
        crate::orders::status_label(&self.status)
    }
}

#[derive(Debug, Clone)]
pub struct StatusCount {
    pub status: String,
    pub count: i64,
}

impl StatusCount {
    pub fn label(&self) -> &'static str {
        crate::orders::status_label(&self.status)
    }
}

pub async fn list_orders(
    pool: &PgPool,
    status: Option<OrderStatus>,
    search: Option<&str>,
    request: PageRequest,
) -> Result<Paged<AdminOrderRow>, DbError> {
    let search = search.map(|value| format!("%{value}%"));
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!"
           FROM orders o
           JOIN users u ON u.id = o.visitor_user_id
           JOIN agencies a ON a.id = o.agency_id
           JOIN workers w ON w.id = o.worker_id
           WHERE ($1::text IS NULL OR o.status = $1)
             AND ($2::text IS NULL OR o.code ILIKE $2 OR u.name ILIKE $2 OR a.company_name ILIKE $2 OR w.name ILIKE $2)"#,
        status.map(OrderStatus::code),
        search
    )
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as!(
        AdminOrderRow,
        "SELECT o.code, o.status, u.name AS visitor_name, a.company_name AS agency_name, w.name AS worker_name,
                o.total_idr, o.created_at
         FROM orders o
         JOIN users u ON u.id = o.visitor_user_id
         JOIN agencies a ON a.id = o.agency_id
         JOIN workers w ON w.id = o.worker_id
         WHERE ($1::text IS NULL OR o.status = $1)
           AND ($2::text IS NULL OR o.code ILIKE $2 OR u.name ILIKE $2 OR a.company_name ILIKE $2 OR w.name ILIKE $2)
         ORDER BY o.created_at DESC, o.id DESC LIMIT $3 OFFSET $4",
        status.map(OrderStatus::code),
        search,
        request.limit(),
        request.offset()
    )
    .fetch_all(pool)
    .await?;
    Ok(Paged::new(rows, total, request))
}

pub async fn order_status_counts(pool: &PgPool) -> Result<Vec<StatusCount>, DbError> {
    let rows = sqlx::query_as!(
        StatusCount,
        r#"SELECT status, count(*) AS "count!" FROM orders GROUP BY status ORDER BY count(*) DESC"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct LedgerEntryRow {
    pub entry_key: String,
    pub debit_account: String,
    pub credit_account: String,
    pub amount_idr: i64,
    pub ref_type: String,
    pub ref_id: i64,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl LedgerEntryRow {
    pub fn amount(&self) -> MoneyIdr {
        MoneyIdr::new(self.amount_idr).unwrap_or_default()
    }
}

pub async fn order_ledger(pool: &PgPool, order_id: i64) -> Result<Vec<LedgerEntryRow>, DbError> {
    let rows = sqlx::query_as!(
        LedgerEntryRow,
        "SELECT entry_key, debit_account, credit_account, amount_idr, ref_type, ref_id, description, created_at
         FROM wallet_ledgers
         WHERE (ref_type = 'order' AND ref_id = $1)
            OR (ref_type = 'refund' AND ref_id IN (SELECT id FROM refunds WHERE order_id = $1))
            OR (ref_type = 'payout' AND ref_id IN (SELECT id FROM payouts WHERE order_id = $1))
         ORDER BY created_at, id",
        order_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct PaymentRow {
    pub order_code: String,
    pub visitor_name: String,
    pub status: String,
    pub amount_idr: i64,
    pub payment_type: Option<String>,
    pub bank: Option<String>,
    pub attempts: i64,
    pub settled_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

impl PaymentRow {
    pub fn amount(&self) -> MoneyIdr {
        MoneyIdr::new(self.amount_idr).unwrap_or_default()
    }

    pub fn status_label(&self) -> &'static str {
        payment_status_label(&self.status)
    }

    pub fn method(&self) -> String {
        match (&self.payment_type, &self.bank) {
            (Some(_), Some(bank)) => format!("VA {}", bank.to_uppercase()),
            (Some(kind), None) if kind == "echannel" => "Mandiri Bill".to_owned(),
            (Some(kind), None) if kind == "gopay" => "GoPay / QRIS".to_owned(),
            (Some(kind), None) => kind.clone(),
            (None, _) => "-".to_owned(),
        }
    }
}

pub fn payment_status_label(code: &str) -> &'static str {
    code.parse::<PaymentStatus>()
        .map_or("-", PaymentStatus::label)
}

pub async fn list_payments(
    pool: &PgPool,
    status: Option<PaymentStatus>,
    request: PageRequest,
) -> Result<Paged<PaymentRow>, DbError> {
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!" FROM payments WHERE ($1::text IS NULL OR status = $1)"#,
        status.map(PaymentStatus::code)
    )
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as!(
        PaymentRow,
        r#"SELECT o.code AS order_code, u.name AS visitor_name, p.status, p.amount_idr,
                  pa.payment_type AS "payment_type?", pa.bank,
                  (SELECT count(*) FROM payment_attempts x WHERE x.order_id = o.id) AS "attempts!",
                  p.settled_at, p.updated_at
           FROM payments p
           JOIN orders o ON o.id = p.order_id
           JOIN users u ON u.id = o.visitor_user_id
           LEFT JOIN payment_attempts pa ON pa.id = p.active_attempt_id
           WHERE ($1::text IS NULL OR p.status = $1)
           ORDER BY p.updated_at DESC, p.order_id DESC LIMIT $2 OFFSET $3"#,
        status.map(PaymentStatus::code),
        request.limit(),
        request.offset()
    )
    .fetch_all(pool)
    .await?;
    Ok(Paged::new(rows, total, request))
}

#[derive(Debug, Clone)]
pub struct AttemptRow {
    pub attempt_no: i32,
    pub midtrans_order_id: String,
    pub transaction_id: Option<String>,
    pub payment_type: String,
    pub bank: Option<String>,
    pub status: String,
    pub amount_idr: i64,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub processed_at: Option<DateTime<Utc>>,
}

impl AttemptRow {
    pub fn status_label(&self) -> &'static str {
        payment_status_label(&self.status)
    }

    pub fn is_pending(&self) -> bool {
        self.status == PaymentStatus::Pending.code()
    }

    pub fn amount(&self) -> MoneyIdr {
        MoneyIdr::new(self.amount_idr).unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub struct CallbackRow {
    pub payload: Value,
    pub signature_valid: bool,
    pub received_at: DateTime<Utc>,
}

impl CallbackRow {
    pub fn status(&self) -> String {
        self.payload
            .get("transaction_status")
            .and_then(Value::as_str)
            .unwrap_or("-")
            .to_owned()
    }

    pub fn pretty(&self) -> String {
        serde_json::to_string_pretty(&self.payload).unwrap_or_default()
    }
}

pub async fn payment_attempts(pool: &PgPool, order_id: i64) -> Result<Vec<AttemptRow>, DbError> {
    let rows = sqlx::query_as!(
        AttemptRow,
        "SELECT attempt_no, midtrans_order_id, transaction_id, payment_type, bank, status, amount_idr, error_message,
                created_at, processed_at
         FROM payment_attempts WHERE order_id = $1 ORDER BY attempt_no",
        order_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn payment_callbacks(pool: &PgPool, order_id: i64) -> Result<Vec<CallbackRow>, DbError> {
    let rows = sqlx::query_as!(
        CallbackRow,
        "SELECT c.payload, c.signature_valid, c.received_at FROM payment_callbacks c
         JOIN payment_attempts pa ON pa.id = c.attempt_id
         WHERE pa.order_id = $1 ORDER BY c.received_at DESC",
        order_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct EscrowRow {
    pub order_code: String,
    pub status: String,
    pub amount_idr: i64,
    pub visitor_name: String,
    pub agency_name: String,
    pub held_at: DateTime<Utc>,
    pub released_at: Option<DateTime<Utc>>,
    pub refunded_at: Option<DateTime<Utc>>,
}

impl EscrowRow {
    pub fn amount(&self) -> MoneyIdr {
        MoneyIdr::new(self.amount_idr).unwrap_or_default()
    }

    pub fn status_label(&self) -> &'static str {
        escrow_status_label(&self.status)
    }
}

pub fn escrow_status_label(code: &str) -> &'static str {
    code.parse::<EscrowStatus>()
        .map_or("-", EscrowStatus::label)
}

pub async fn list_escrow(
    pool: &PgPool,
    status: Option<EscrowStatus>,
    request: PageRequest,
) -> Result<Paged<EscrowRow>, DbError> {
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!" FROM escrow_holds WHERE ($1::text IS NULL OR status = $1)"#,
        status.map(EscrowStatus::code)
    )
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as!(
        EscrowRow,
        "SELECT o.code AS order_code, e.status, e.amount_idr, u.name AS visitor_name, a.company_name AS agency_name,
                e.held_at, e.released_at, e.refunded_at
         FROM escrow_holds e
         JOIN orders o ON o.id = e.order_id
         JOIN users u ON u.id = o.visitor_user_id
         JOIN agencies a ON a.id = o.agency_id
         WHERE ($1::text IS NULL OR e.status = $1)
         ORDER BY e.held_at DESC, e.id DESC LIMIT $2 OFFSET $3",
        status.map(EscrowStatus::code),
        request.limit(),
        request.offset()
    )
    .fetch_all(pool)
    .await?;
    Ok(Paged::new(rows, total, request))
}

pub async fn escrow_total(pool: &PgPool, status: Option<EscrowStatus>) -> Result<i64, DbError> {
    let total = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount_idr), 0)::bigint AS "total!" FROM escrow_holds WHERE ($1::text IS NULL OR status = $1)"#,
        status.map(EscrowStatus::code)
    )
    .fetch_one(pool)
    .await?;
    Ok(total)
}
