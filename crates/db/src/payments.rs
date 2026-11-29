use chrono::{DateTime, Utc};
use domain::codes::midtrans_order_id;
use domain::ledger;
use domain::money::MoneyIdr;
use domain::status::{OrderStatus, OrderTrigger, PaymentStatus};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::catalog::money;
use crate::error::{ActionError, DbError};
use crate::events::{self, Actor, NewEvent};
use crate::notifications;

#[derive(Debug, Clone)]
pub struct ChargePlan {
    pub attempt_id: i64,
    pub order_id: i64,
    pub order_code: String,
    pub midtrans_order_id: String,
    pub amount: MoneyIdr,
    pub customer_name: String,
    pub customer_email: String,
    pub customer_phone: String,
    pub item_name: String,
    pub previous_pending: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChargeRecord<'a> {
    pub transaction_id: Option<&'a str>,
    pub status: PaymentStatus,
    pub instruction: Value,
    pub raw: &'a Value,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateSource {
    Webhook,
    Reconciliation,
}

impl UpdateSource {
    fn role(self) -> &'static str {
        match self {
            UpdateSource::Webhook => "midtrans",
            UpdateSource::Reconciliation => "system",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PaymentUpdate<'a> {
    pub midtrans_order_id: &'a str,
    pub status: PaymentStatus,
    pub amount: Option<MoneyIdr>,
    pub transaction_id: Option<&'a str>,
    pub payload: &'a Value,
    pub source: UpdateSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOutcome {
    Unchanged,
    Recorded,
    Settled,
    Failed,
    AmountMismatch,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("transaksi pembayaran tidak dikenal")]
    UnknownAttempt,
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for UpdateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::Sqlx(error))
    }
}

pub async fn begin_attempt(
    pool: &PgPool,
    visitor_user_id: i64,
    order_code: &str,
    payment_type: &str,
    bank: Option<&str>,
) -> Result<ChargePlan, ActionError> {
    let mut tx = pool.begin().await?;
    let order = sqlx::query!(
        r#"SELECT o.id, o.code, o.status, o.total_idr, u.name, u.email::text AS "email!", u.phone,
                  w.name AS worker_name, c.name AS category_name
           FROM orders o
           JOIN users u ON u.id = o.visitor_user_id
           JOIN workers w ON w.id = o.worker_id
           JOIN service_categories c ON c.id = o.category_id
           WHERE o.visitor_user_id = $1 AND o.code = $2 FOR UPDATE OF o"#,
        visitor_user_id,
        order_code
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    if order.status != OrderStatus::PendingPayment.code() {
        return Err(ActionError::Rule(
            "Pesanan ini tidak sedang menunggu pembayaran".into(),
        ));
    }
    let attempt_no = sqlx::query_scalar!(
        r#"SELECT COALESCE(max(attempt_no), 0) + 1 AS "next!" FROM payment_attempts WHERE order_id = $1"#,
        order.id
    )
    .fetch_one(&mut *tx)
    .await?;
    let previous_pending = sqlx::query_scalar!(
        "SELECT pa.midtrans_order_id FROM payments p JOIN payment_attempts pa ON pa.id = p.active_attempt_id
         WHERE p.order_id = $1 AND pa.status = 'pending'",
        order.id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let midtrans_id = midtrans_order_id(&order.code, attempt_no);
    let attempt_id = sqlx::query_scalar!(
        "INSERT INTO payment_attempts (order_id, attempt_no, midtrans_order_id, payment_type, bank, status, amount_idr)
         VALUES ($1, $2, $3, $4, $5, 'initiated', $6) RETURNING id",
        order.id,
        attempt_no,
        midtrans_id,
        payment_type,
        bank,
        order.total_idr
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ChargePlan {
        attempt_id,
        order_id: order.id,
        order_code: order.code,
        midtrans_order_id: midtrans_id,
        amount: money(order.total_idr)?,
        customer_name: order.name,
        customer_email: order.email,
        customer_phone: order.phone,
        item_name: format!("{} - {}", order.category_name, order.worker_name),
        previous_pending,
    })
}

pub async fn mark_superseded(pool: &PgPool, midtrans_id: &str) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE payment_attempts SET status = 'cancel', processed_at = now()
         WHERE midtrans_order_id = $1 AND status IN ('initiated', 'pending')",
        midtrans_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn record_charge(
    pool: &PgPool,
    plan: &ChargePlan,
    record: ChargeRecord<'_>,
) -> Result<(), DbError> {
    let mut tx = pool.begin().await?;
    sqlx::query!(
        "UPDATE payment_attempts SET status = $2, transaction_id = $3, response_payload = $4, expires_at = $5
         WHERE id = $1",
        plan.attempt_id,
        record.status.code(),
        record.transaction_id,
        json!({ "instruction": record.instruction, "raw": record.raw }),
        record.expires_at
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO payments (order_id, active_attempt_id, status, amount_idr) VALUES ($1, $2, $3, $4)
         ON CONFLICT (order_id) DO UPDATE SET active_attempt_id = EXCLUDED.active_attempt_id, status = EXCLUDED.status",
        plan.order_id,
        plan.attempt_id,
        record.status.code(),
        plan.amount.amount()
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn record_charge_failure(
    pool: &PgPool,
    attempt_id: i64,
    message: &str,
) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE payment_attempts SET status = 'cancel', error_message = $2, processed_at = now() WHERE id = $1",
        attempt_id,
        message
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn log_invalid_callback(pool: &PgPool, payload: &Value) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO payment_callbacks (attempt_id, payload, signature_valid) VALUES (NULL, $1, false)",
        payload
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn stale_pending(pool: &PgPool, older_than_minutes: i32) -> Result<Vec<String>, DbError> {
    let rows = sqlx::query_scalar!(
        "SELECT midtrans_order_id FROM payment_attempts
         WHERE status = 'pending' AND created_at <= now() - make_interval(mins => $1)
         ORDER BY created_at LIMIT 100",
        older_than_minutes
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

struct LockedOrder {
    id: i64,
    code: String,
    status: String,
    total_idr: i64,
    visitor_user_id: i64,
    agency_user_id: i64,
    active_attempt_id: Option<i64>,
}

struct LockedAttempt {
    id: i64,
    status: String,
}

pub async fn apply_update(
    pool: &PgPool,
    update: PaymentUpdate<'_>,
) -> Result<UpdateOutcome, UpdateError> {
    let mut tx = pool.begin().await?;
    let order_id = sqlx::query_scalar!(
        "SELECT order_id FROM payment_attempts WHERE midtrans_order_id = $1",
        update.midtrans_order_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(UpdateError::UnknownAttempt)?;
    let order = sqlx::query_as!(
        LockedOrder,
        "SELECT o.id, o.code, o.status, o.total_idr, o.visitor_user_id, a.user_id AS agency_user_id,
                p.active_attempt_id AS \"active_attempt_id?\"
         FROM orders o
         JOIN agencies a ON a.id = o.agency_id
         LEFT JOIN payments p ON p.order_id = o.id
         WHERE o.id = $1 FOR UPDATE OF o",
        order_id
    )
    .fetch_one(&mut *tx)
    .await?;
    let attempt = sqlx::query_as!(
        LockedAttempt,
        "SELECT id, status FROM payment_attempts WHERE midtrans_order_id = $1 FOR UPDATE",
        update.midtrans_order_id
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO payment_callbacks (attempt_id, payload, signature_valid) VALUES ($1, $2, true)",
        attempt.id,
        update.payload
    )
    .execute(&mut *tx)
    .await?;
    let current = parse_payment_status(&attempt.status)?;
    if current == update.status || !current.can_move_to(update.status) {
        tx.commit().await?;
        return Ok(UpdateOutcome::Unchanged);
    }
    let outcome = match update.status {
        PaymentStatus::Settlement => settle(&mut tx, &order, &attempt, &update).await?,
        status if status.is_failure() => fail(&mut tx, &order, &attempt, &update).await?,
        PaymentStatus::Refund | PaymentStatus::Chargeback => {
            flag_reversal(&mut tx, &order, &attempt, &update).await?
        }
        _ => {
            set_attempt_status(&mut tx, attempt.id, update.status, update.transaction_id).await?;
            UpdateOutcome::Recorded
        }
    };
    tx.commit().await?;
    Ok(outcome)
}

async fn settle(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    attempt: &LockedAttempt,
    update: &PaymentUpdate<'_>,
) -> Result<UpdateOutcome, UpdateError> {
    let total = money(order.total_idr)?;
    if update.amount != Some(total) {
        set_attempt_status(
            tx,
            attempt.id,
            PaymentStatus::AmountMismatch,
            update.transaction_id,
        )
        .await?;
        let detail = json!({ "order_code": order.code, "expected": total.amount(), "received": update.amount.map(MoneyIdr::amount) });
        record_audit(
            tx,
            "payment_amount_mismatch",
            order.id,
            update.source,
            detail.clone(),
        )
        .await?;
        notifications::notify_admins(tx, "payment_amount_mismatch", detail).await?;
        return Ok(UpdateOutcome::AmountMismatch);
    }
    set_attempt_status(
        tx,
        attempt.id,
        PaymentStatus::Settlement,
        update.transaction_id,
    )
    .await?;
    let from = parse_order_status(&order.status)?;
    let Ok(to) = from.transition(OrderTrigger::PaymentSettled) else {
        let detail = json!({ "order_code": order.code, "order_status": order.status });
        record_audit(
            tx,
            "payment_settled_for_inactive_order",
            order.id,
            update.source,
            detail.clone(),
        )
        .await?;
        notifications::notify_admins(tx, "payment_settled_for_inactive_order", detail).await?;
        return Ok(UpdateOutcome::Recorded);
    };
    sqlx::query!(
        "UPDATE orders SET status = $2 WHERE id = $1",
        order.id,
        to.code()
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "UPDATE payments SET status = 'settlement', settled_at = now(), active_attempt_id = $2 WHERE order_id = $1",
        order.id,
        attempt.id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "INSERT INTO escrow_holds (order_id, amount_idr, status) VALUES ($1, $2, 'hold') ON CONFLICT (order_id) DO NOTHING",
        order.id,
        total.amount()
    )
    .execute(&mut **tx)
    .await?;
    crate::ledger::post(tx, &ledger::settlement(order.id, &order.code, total)).await?;
    events::record(
        tx,
        NewEvent {
            order_id: order.id,
            event_type: "payment_settled",
            from: Some(from),
            to: Some(to),
            actor: Actor {
                user_id: None,
                role: update.source.role(),
            },
            description: "Pembayaran diterima dan dana ditahan di escrow",
        },
    )
    .await?;
    record_audit(
        tx,
        "payment_settled",
        order.id,
        update.source,
        json!({ "amount": total.amount() }),
    )
    .await?;
    let data = json!({ "order_code": order.code });
    notifications::notify(tx, order.visitor_user_id, "payment_settled", data.clone()).await?;
    notifications::notify(tx, order.agency_user_id, "order_paid", data).await?;
    Ok(UpdateOutcome::Settled)
}

async fn fail(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    attempt: &LockedAttempt,
    update: &PaymentUpdate<'_>,
) -> Result<UpdateOutcome, UpdateError> {
    set_attempt_status(tx, attempt.id, update.status, update.transaction_id).await?;
    let is_active = order.active_attempt_id == Some(attempt.id);
    let from = parse_order_status(&order.status)?;
    let Ok(to) = from.transition(OrderTrigger::PaymentFailed) else {
        return Ok(UpdateOutcome::Recorded);
    };
    if !is_active {
        return Ok(UpdateOutcome::Recorded);
    }
    sqlx::query!(
        "UPDATE orders SET status = $2, cancelled_at = now() WHERE id = $1",
        order.id,
        to.code()
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "UPDATE payments SET status = $2 WHERE order_id = $1",
        order.id,
        update.status.code()
    )
    .execute(&mut **tx)
    .await?;
    let description = format!(
        "Pembayaran {} sehingga pesanan dibatalkan",
        update.status.label().to_lowercase()
    );
    events::record(
        tx,
        NewEvent {
            order_id: order.id,
            event_type: "payment_failed",
            from: Some(from),
            to: Some(to),
            actor: Actor {
                user_id: None,
                role: update.source.role(),
            },
            description: &description,
        },
    )
    .await?;
    record_audit(
        tx,
        "payment_failed",
        order.id,
        update.source,
        json!({ "status": update.status.code() }),
    )
    .await?;
    notifications::notify(
        tx,
        order.visitor_user_id,
        "payment_failed",
        json!({ "order_code": order.code }),
    )
    .await?;
    Ok(UpdateOutcome::Failed)
}

async fn flag_reversal(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    attempt: &LockedAttempt,
    update: &PaymentUpdate<'_>,
) -> Result<UpdateOutcome, UpdateError> {
    set_attempt_status(tx, attempt.id, update.status, update.transaction_id).await?;
    let detail = json!({ "order_code": order.code, "status": update.status.code() });
    record_audit(
        tx,
        "payment_reversal_detected",
        order.id,
        update.source,
        detail.clone(),
    )
    .await?;
    notifications::notify_admins(tx, "payment_reversal_detected", detail).await?;
    Ok(UpdateOutcome::Recorded)
}

async fn set_attempt_status(
    tx: &mut Transaction<'_, Postgres>,
    attempt_id: i64,
    status: PaymentStatus,
    transaction_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE payment_attempts SET status = $2, transaction_id = COALESCE($3, transaction_id), processed_at = now()
         WHERE id = $1",
        attempt_id,
        status.code(),
        transaction_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn record_audit(
    tx: &mut Transaction<'_, Postgres>,
    action: &str,
    order_id: i64,
    source: UpdateSource,
    after: Value,
) -> Result<(), sqlx::Error> {
    audit::record(
        &mut **tx,
        AuditEntry {
            action,
            entity_type: "order",
            entity_id: order_id,
            actor_user_id: None,
            actor_role: Some(source.role()),
            before: None,
            after: Some(after),
        },
    )
    .await
}

fn parse_payment_status(value: &str) -> Result<PaymentStatus, UpdateError> {
    value.parse().map_err(|error: domain::status::StatusError| {
        UpdateError::Db(DbError::InvalidData(error.to_string()))
    })
}

fn parse_order_status(value: &str) -> Result<OrderStatus, UpdateError> {
    value.parse().map_err(|error: domain::status::StatusError| {
        UpdateError::Db(DbError::InvalidData(error.to_string()))
    })
}
