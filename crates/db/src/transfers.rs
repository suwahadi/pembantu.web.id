use chrono::{DateTime, Utc};
use domain::bank::mask_account_no;
use domain::ledger;
use domain::money::MoneyIdr;
use domain::status::{
    DisputeTrigger, EscrowStatus, OrderTrigger, PayoutStatus, RefundStatus, Settlement,
    TransferTrigger,
};
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::catalog::money;
use crate::error::{ActionError, DbError};
use crate::events::Actor;
use crate::flow::{self, Change, LockedOrder, OrderKey};
use crate::notifications;

const PARTIAL_DECISION: &str = "partial";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Refund,
    Payout,
}

impl Kind {
    fn entity(self) -> &'static str {
        match self {
            Kind::Refund => "refund",
            Kind::Payout => "payout",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransferRow {
    pub id: i64,
    pub order_code: String,
    pub payee_name: String,
    pub status: String,
    pub amount_idr: i64,
    pub bank_name: Option<String>,
    pub account_no: Option<String>,
    pub account_name: Option<String>,
    pub transfer_ref: Option<String>,
    pub proof_file_path: Option<String>,
    pub note: Option<String>,
    pub paid_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub cancellable: bool,
}

impl TransferRow {
    pub fn amount(&self) -> MoneyIdr {
        MoneyIdr::new(self.amount_idr).unwrap_or_default()
    }

    pub fn refund_status_label(&self) -> &'static str {
        refund_status_label(&self.status)
    }

    pub fn payout_status_label(&self) -> &'static str {
        payout_status_label(&self.status)
    }

    pub fn is_status(&self, code: &str) -> bool {
        self.status == code
    }

    pub fn has_bank(&self) -> bool {
        self.account_no.is_some()
    }

    pub fn masked_account(&self) -> String {
        self.account_no
            .as_deref()
            .map(mask_account_no)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub struct Proof<'a> {
    pub file_path: &'a str,
    pub transfer_ref: &'a str,
    pub note: Option<&'a str>,
}

pub fn refund_status_label(code: &str) -> &'static str {
    code.parse::<RefundStatus>()
        .map_or("-", RefundStatus::label)
}

pub fn payout_status_label(code: &str) -> &'static str {
    code.parse::<PayoutStatus>()
        .map_or("-", PayoutStatus::label)
}

pub async fn list_refunds(
    pool: &PgPool,
    status: Option<RefundStatus>,
) -> Result<Vec<TransferRow>, DbError> {
    let status = status.map(RefundStatus::code);
    let rows = sqlx::query_as!(
        TransferRow,
        r#"SELECT r.id, o.code AS order_code, u.name AS payee_name, r.status, r.amount_idr,
                r.bank_name_snapshot AS bank_name, r.account_no_snapshot AS account_no,
                r.account_name_snapshot AS account_name, r.transfer_ref, r.proof_file_path, r.admin_note AS note,
                r.paid_at, r.created_at,
                NOT EXISTS (SELECT 1 FROM disputes d WHERE d.id = r.dispute_id AND d.decision = 'partial') AS "cancellable!"
         FROM refunds r JOIN orders o ON o.id = r.order_id JOIN users u ON u.id = r.payee_user_id
         WHERE ($1::text IS NULL OR r.status = $1)
         ORDER BY (r.status IN ('queued', 'processing')) DESC, r.created_at"#,
        status
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_payouts(
    pool: &PgPool,
    status: Option<PayoutStatus>,
) -> Result<Vec<TransferRow>, DbError> {
    let status = status.map(PayoutStatus::code);
    let rows = sqlx::query_as!(
        TransferRow,
        r#"SELECT p.id, o.code AS order_code, a.company_name AS payee_name, p.status, p.amount_idr,
                p.bank_name_snapshot AS bank_name, p.account_no_snapshot AS account_no,
                p.account_name_snapshot AS account_name, p.transfer_ref, p.proof_file_path,
                COALESCE(p.failure_reason, p.admin_note) AS note, p.paid_at, p.created_at, false AS "cancellable!"
         FROM payouts p JOIN orders o ON o.id = p.order_id JOIN agencies a ON a.id = p.agency_id
         WHERE ($1::text IS NULL OR p.status = $1)
         ORDER BY (p.status IN ('queued', 'processing', 'failed')) DESC, p.created_at"#,
        status
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn refunds_for_order(pool: &PgPool, order_id: i64) -> Result<Vec<TransferRow>, DbError> {
    let rows = sqlx::query_as!(
        TransferRow,
        r#"SELECT r.id, o.code AS order_code, u.name AS payee_name, r.status, r.amount_idr,
                r.bank_name_snapshot AS bank_name, r.account_no_snapshot AS account_no,
                r.account_name_snapshot AS account_name, r.transfer_ref, r.proof_file_path, r.admin_note AS note,
                r.paid_at, r.created_at,
                NOT EXISTS (SELECT 1 FROM disputes d WHERE d.id = r.dispute_id AND d.decision = 'partial') AS "cancellable!"
         FROM refunds r JOIN orders o ON o.id = r.order_id JOIN users u ON u.id = r.payee_user_id
         WHERE r.order_id = $1 ORDER BY r.id"#,
        order_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn payouts_for_order(pool: &PgPool, order_id: i64) -> Result<Vec<TransferRow>, DbError> {
    let rows = sqlx::query_as!(
        TransferRow,
        r#"SELECT p.id, o.code AS order_code, a.company_name AS payee_name, p.status, p.amount_idr,
                p.bank_name_snapshot AS bank_name, p.account_no_snapshot AS account_no,
                p.account_name_snapshot AS account_name, p.transfer_ref, p.proof_file_path,
                COALESCE(p.failure_reason, p.admin_note) AS note, p.paid_at, p.created_at, false AS "cancellable!"
         FROM payouts p JOIN orders o ON o.id = p.order_id JOIN agencies a ON a.id = p.agency_id
         WHERE p.order_id = $1 ORDER BY p.id"#,
        order_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn start_processing(
    pool: &PgPool,
    kind: Kind,
    id: i64,
    admin_user_id: i64,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let (order, status) = lock_transfer(&mut tx, kind, id).await?;
    ensure_bank(&mut tx, kind, id, &order).await?;
    let next = next_status(kind, &status, TransferTrigger::StartProcessing)?;
    set_status(&mut tx, kind, id, &next).await?;
    record(
        &mut tx,
        kind,
        id,
        admin_user_id,
        "processing",
        json!({ "status": next }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn mark_paid(
    pool: &PgPool,
    kind: Kind,
    id: i64,
    admin_user_id: i64,
    proof: Proof<'_>,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let (order, status) = lock_transfer(&mut tx, kind, id).await?;
    ensure_bank(&mut tx, kind, id, &order).await?;
    let next = next_status(kind, &status, TransferTrigger::MarkPaid)?;
    let amount = transfer_amount(&mut tx, kind, id).await?;
    match kind {
        Kind::Refund => {
            sqlx::query!(
                "UPDATE refunds SET status = $2, proof_file_path = $3, transfer_ref = $4, admin_note = $5, paid_at = now(),
                        processed_by = $6
                 WHERE id = $1",
                id,
                next,
                proof.file_path,
                proof.transfer_ref,
                proof.note,
                admin_user_id
            )
            .execute(&mut *tx)
            .await?;
            crate::ledger::post(
                &mut tx,
                &[ledger::refund_paid(id, order.visitor_user_id, amount)],
            )
            .await?;
        }
        Kind::Payout => {
            sqlx::query!(
                "UPDATE payouts SET status = $2, proof_file_path = $3, transfer_ref = $4, admin_note = $5, paid_at = now(),
                        processed_by = $6, failure_reason = NULL
                 WHERE id = $1",
                id,
                next,
                proof.file_path,
                proof.transfer_ref,
                proof.note,
                admin_user_id
            )
            .execute(&mut *tx)
            .await?;
            crate::ledger::post(&mut tx, &[ledger::payout_paid(id, order.agency_id, amount)])
                .await?;
        }
    }
    let settlement = Settlement {
        split: is_split(&mut tx, order.id).await?,
        counterpart_paid: counterpart_paid(&mut tx, kind, order.id).await?,
    };
    let (trigger, description, recipient) = match kind {
        Kind::Refund => (
            OrderTrigger::RefundPaid(settlement),
            "Refund ditransfer ke pengunjung",
            order.visitor_user_id,
        ),
        Kind::Payout => (
            OrderTrigger::PayoutPaid(settlement),
            "Payout ditransfer ke agency",
            order.agency_user_id,
        ),
    };
    let actor = Actor {
        user_id: Some(admin_user_id),
        role: "admin",
    };
    let change = Change {
        trigger,
        event_type: if kind == Kind::Refund {
            "refund_paid"
        } else {
            "payout_paid"
        },
        description,
        actor,
    };
    if order
        .status
        .transition(trigger)
        .is_ok_and(|next| next != order.status)
    {
        flow::change_status(&mut tx, &order, change).await?;
    }
    record(
        &mut tx,
        kind,
        id,
        admin_user_id,
        "paid",
        json!({ "transfer_ref": proof.transfer_ref, "amount": amount.amount() }),
    )
    .await?;
    notifications::notify(
        &mut tx,
        recipient,
        "transfer_completed",
        json!({ "order_code": order.code, "kind": kind.entity(), "amount": amount.amount() }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn mark_payout_failed(
    pool: &PgPool,
    id: i64,
    admin_user_id: i64,
    reason: &str,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let (order, status) = lock_transfer(&mut tx, Kind::Payout, id).await?;
    let next = next_status(Kind::Payout, &status, TransferTrigger::MarkFailed)?;
    sqlx::query!(
        "UPDATE payouts SET status = $2, failure_reason = $3 WHERE id = $1",
        id,
        next,
        reason
    )
    .execute(&mut *tx)
    .await?;
    record(
        &mut tx,
        Kind::Payout,
        id,
        admin_user_id,
        "failed",
        json!({ "reason": reason }),
    )
    .await?;
    notifications::notify(
        &mut tx,
        order.agency_user_id,
        "payout_failed",
        json!({ "order_code": order.code, "reason": reason }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn retry_payout(pool: &PgPool, id: i64, admin_user_id: i64) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let (order, status) = lock_transfer(&mut tx, Kind::Payout, id).await?;
    let next = next_status(Kind::Payout, &status, TransferTrigger::Retry)?;
    set_status(&mut tx, Kind::Payout, id, &next).await?;
    refresh_bank(&mut tx, Kind::Payout, id, &order).await?;
    record(
        &mut tx,
        Kind::Payout,
        id,
        admin_user_id,
        "requeued",
        json!({ "status": next }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn cancel_refund(
    pool: &PgPool,
    id: i64,
    admin_user_id: i64,
    reason: &str,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let (order, status) = lock_transfer(&mut tx, Kind::Refund, id).await?;
    if is_split(&mut tx, order.id).await? {
        return Err(ActionError::Rule(
            "Refund dari keputusan pembagian dana tidak dapat dibatalkan".into(),
        ));
    }
    let next = next_status(Kind::Refund, &status, TransferTrigger::Cancel)?;
    let refund = sqlx::query!(
        "SELECT dispute_id, amount_idr FROM refunds WHERE id = $1",
        id
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE refunds SET status = $2, admin_note = $3 WHERE id = $1",
        id,
        next,
        reason
    )
    .execute(&mut *tx)
    .await?;
    crate::ledger::post(
        &mut tx,
        &[ledger::refund_cancelled(
            id,
            order.visitor_user_id,
            money(refund.amount_idr)?,
        )],
    )
    .await?;
    reopen_escrow(&mut tx, order.id).await?;
    if let Some(dispute_id) = refund.dispute_id {
        let (current, _) = crate::disputes::lock_dispute(&mut tx, dispute_id).await?;
        let reopened = current
            .transition(DisputeTrigger::Reopen)
            .map_err(|error| ActionError::Rule(error.to_string()))?;
        sqlx::query!(
            "UPDATE disputes SET status = $2, decision = NULL, refund_amount_idr = 0, release_amount_idr = 0,
                    resolved_at = NULL, resolved_by_user_id = NULL
             WHERE id = $1",
            dispute_id,
            reopened.code()
        )
        .execute(&mut *tx)
        .await?;
    }
    let actor = Actor {
        user_id: Some(admin_user_id),
        role: "admin",
    };
    let change = Change {
        trigger: OrderTrigger::RefundCancelled,
        event_type: "refund_cancelled",
        description: "Refund dibatalkan admin, dispute ditinjau ulang",
        actor,
    };
    flow::change_status(&mut tx, &order, change).await?;
    record(
        &mut tx,
        Kind::Refund,
        id,
        admin_user_id,
        "cancelled",
        json!({ "reason": reason }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn reopen_escrow(
    tx: &mut Transaction<'_, Postgres>,
    order_id: i64,
) -> Result<(), ActionError> {
    let current = sqlx::query_scalar!(
        "SELECT status FROM escrow_holds WHERE order_id = $1 FOR UPDATE",
        order_id
    )
    .fetch_one(&mut **tx)
    .await?;
    let next = current
        .parse::<EscrowStatus>()
        .and_then(EscrowStatus::reopen)
        .map_err(|error| ActionError::Rule(error.to_string()))?;
    sqlx::query!(
        "UPDATE escrow_holds SET status = $2, refunded_at = NULL WHERE order_id = $1",
        order_id,
        next.code()
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn lock_transfer(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    id: i64,
) -> Result<(LockedOrder, String), ActionError> {
    let order_id = match kind {
        Kind::Refund => {
            sqlx::query_scalar!("SELECT order_id FROM refunds WHERE id = $1", id)
                .fetch_optional(&mut **tx)
                .await?
        }
        Kind::Payout => {
            sqlx::query_scalar!("SELECT order_id FROM payouts WHERE id = $1", id)
                .fetch_optional(&mut **tx)
                .await?
        }
    }
    .ok_or(ActionError::NotFound)?;
    let order = flow::lock_order(tx, OrderKey::Id(order_id)).await?;
    let status = match kind {
        Kind::Refund => {
            sqlx::query_scalar!("SELECT status FROM refunds WHERE id = $1 FOR UPDATE", id)
                .fetch_one(&mut **tx)
                .await?
        }
        Kind::Payout => {
            sqlx::query_scalar!("SELECT status FROM payouts WHERE id = $1 FOR UPDATE", id)
                .fetch_one(&mut **tx)
                .await?
        }
    };
    Ok((order, status))
}

fn next_status(kind: Kind, current: &str, trigger: TransferTrigger) -> Result<String, ActionError> {
    let rejected =
        |_| ActionError::Rule("Aksi ini tidak tersedia untuk status transfer saat ini".into());
    match kind {
        Kind::Refund => current
            .parse::<RefundStatus>()
            .and_then(|status| status.transition(trigger))
            .map(|status| status.code().to_owned())
            .map_err(rejected),
        Kind::Payout => current
            .parse::<PayoutStatus>()
            .and_then(|status| status.transition(trigger))
            .map(|status| status.code().to_owned())
            .map_err(rejected),
    }
}

async fn set_status(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    id: i64,
    status: &str,
) -> Result<(), sqlx::Error> {
    match kind {
        Kind::Refund => {
            sqlx::query!("UPDATE refunds SET status = $2 WHERE id = $1", id, status)
                .execute(&mut **tx)
                .await?
        }
        Kind::Payout => {
            sqlx::query!("UPDATE payouts SET status = $2 WHERE id = $1", id, status)
                .execute(&mut **tx)
                .await?
        }
    };
    Ok(())
}

async fn transfer_amount(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    id: i64,
) -> Result<MoneyIdr, ActionError> {
    let amount = match kind {
        Kind::Refund => {
            sqlx::query_scalar!("SELECT amount_idr FROM refunds WHERE id = $1", id)
                .fetch_one(&mut **tx)
                .await?
        }
        Kind::Payout => {
            sqlx::query_scalar!("SELECT amount_idr FROM payouts WHERE id = $1", id)
                .fetch_one(&mut **tx)
                .await?
        }
    };
    Ok(money(amount)?)
}

async fn ensure_bank(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    id: i64,
    order: &LockedOrder,
) -> Result<(), ActionError> {
    let has_bank = match kind {
        Kind::Refund => {
            sqlx::query_scalar!(
                r#"SELECT bank_account_id IS NOT NULL AS "has!" FROM refunds WHERE id = $1"#,
                id
            )
            .fetch_one(&mut **tx)
            .await?
        }
        Kind::Payout => {
            sqlx::query_scalar!(
                r#"SELECT bank_account_id IS NOT NULL AS "has!" FROM payouts WHERE id = $1"#,
                id
            )
            .fetch_one(&mut **tx)
            .await?
        }
    };
    if has_bank || refresh_bank(tx, kind, id, order).await? {
        return Ok(());
    }
    Err(ActionError::Rule(match kind {
        Kind::Refund => "Pengunjung belum memiliki rekening utama yang terverifikasi".into(),
        Kind::Payout => "Agency belum memiliki rekening utama yang terverifikasi".into(),
    }))
}

async fn refresh_bank(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    id: i64,
    order: &LockedOrder,
) -> Result<bool, sqlx::Error> {
    let updated = match kind {
        Kind::Refund => sqlx::query!(
            "UPDATE refunds r SET bank_account_id = b.id, bank_name_snapshot = b.bank_name,
                    account_no_snapshot = b.account_no, account_name_snapshot = b.account_name
             FROM users u JOIN bank_accounts b ON b.id = u.primary_bank_account_id
             WHERE r.id = $1 AND u.id = $2 AND b.verified_status = 'verified' AND b.deleted_at IS NULL",
            id,
            order.visitor_user_id
        )
        .execute(&mut **tx)
        .await?
        .rows_affected(),
        Kind::Payout => sqlx::query!(
            "UPDATE payouts p SET bank_account_id = b.id, bank_name_snapshot = b.bank_name,
                    account_no_snapshot = b.account_no, account_name_snapshot = b.account_name
             FROM agencies a JOIN bank_accounts b ON b.id = a.primary_bank_account_id
             WHERE p.id = $1 AND a.id = $2 AND b.verified_status = 'verified' AND b.deleted_at IS NULL",
            id,
            order.agency_id
        )
        .execute(&mut **tx)
        .await?
        .rows_affected(),
    };
    Ok(updated > 0)
}

async fn is_split(tx: &mut Transaction<'_, Postgres>, order_id: i64) -> Result<bool, sqlx::Error> {
    let decision = sqlx::query_scalar!(
        "SELECT decision FROM disputes WHERE order_id = $1 AND status = 'resolved' ORDER BY id DESC LIMIT 1",
        order_id
    )
    .fetch_optional(&mut **tx)
    .await?
    .flatten();
    Ok(decision.as_deref() == Some(PARTIAL_DECISION))
}

async fn counterpart_paid(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    order_id: i64,
) -> Result<bool, sqlx::Error> {
    let paid = match kind {
        Kind::Refund => sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM payouts WHERE order_id = $1 AND status = 'paid') AS "paid!""#,
            order_id
        )
        .fetch_one(&mut **tx)
        .await?,
        Kind::Payout => sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM refunds WHERE order_id = $1 AND status = 'paid') AS "paid!""#,
            order_id
        )
        .fetch_one(&mut **tx)
        .await?,
    };
    Ok(paid)
}

async fn record(
    tx: &mut Transaction<'_, Postgres>,
    kind: Kind,
    id: i64,
    admin_user_id: i64,
    action: &str,
    after: serde_json::Value,
) -> Result<(), sqlx::Error> {
    let action = format!("{}_{action}", kind.entity());
    audit::record(
        &mut **tx,
        AuditEntry {
            action: &action,
            entity_type: kind.entity(),
            entity_id: id,
            actor_user_id: Some(admin_user_id),
            actor_role: Some("admin"),
            before: None,
            after: Some(after),
        },
    )
    .await
}
