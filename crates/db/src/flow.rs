use chrono::{DateTime, Utc};
use domain::ledger;
use domain::money::MoneyIdr;
use domain::status::{EscrowStatus, OrderStatus, OrderTrigger, Resolution};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::catalog::money;
use crate::error::{ActionError, DbError};
use crate::events::{self, Actor, NewEvent};
use crate::notifications;

const PAYOUT_READY: &str = "payout_ready";
const REFUND_READY: &str = "refund_ready";

#[derive(Debug, Clone)]
pub(crate) struct LockedOrder {
    pub id: i64,
    pub code: String,
    pub status: OrderStatus,
    pub status_before_dispute: Option<String>,
    pub visitor_user_id: i64,
    pub agency_id: i64,
    pub agency_user_id: i64,
    pub subtotal_idr: i64,
    pub platform_fee_idr: i64,
    pub total_idr: i64,
    pub completed_at: Option<DateTime<Utc>>,
}

impl LockedOrder {
    pub fn total(&self) -> Result<MoneyIdr, DbError> {
        money(self.total_idr)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum OrderKey<'a> {
    Id(i64),
    VisitorCode(i64, &'a str),
    AgencyCode(i64, &'a str),
}

pub(crate) async fn lock_order(
    tx: &mut Transaction<'_, Postgres>,
    key: OrderKey<'_>,
) -> Result<LockedOrder, ActionError> {
    let (id, visitor, agency, code) = match key {
        OrderKey::Id(id) => (Some(id), None, None, None),
        OrderKey::VisitorCode(visitor, code) => (None, Some(visitor), None, Some(code)),
        OrderKey::AgencyCode(agency, code) => (None, None, Some(agency), Some(code)),
    };
    let row = sqlx::query!(
        "SELECT o.id, o.code, o.status, o.status_before_dispute, o.visitor_user_id, o.agency_id,
                a.user_id AS agency_user_id, o.subtotal_idr, o.platform_fee_idr, o.total_idr, o.completed_at
         FROM orders o JOIN agencies a ON a.id = o.agency_id
         WHERE ($1::bigint IS NULL OR o.id = $1)
           AND ($2::bigint IS NULL OR o.visitor_user_id = $2)
           AND ($3::bigint IS NULL OR o.agency_id = $3)
           AND ($4::text IS NULL OR o.code = $4)
         FOR UPDATE OF o",
        id,
        visitor,
        agency,
        code
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    Ok(LockedOrder {
        id: row.id,
        code: row.code,
        status: row
            .status
            .parse()
            .map_err(|error: domain::status::StatusError| ActionError::Rule(error.to_string()))?,
        status_before_dispute: row.status_before_dispute,
        visitor_user_id: row.visitor_user_id,
        agency_id: row.agency_id,
        agency_user_id: row.agency_user_id,
        subtotal_idr: row.subtotal_idr,
        platform_fee_idr: row.platform_fee_idr,
        total_idr: row.total_idr,
        completed_at: row.completed_at,
    })
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Change<'a> {
    pub trigger: OrderTrigger,
    pub event_type: &'a str,
    pub description: &'a str,
    pub actor: Actor<'a>,
}

pub(crate) async fn change_status(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    change: Change<'_>,
) -> Result<OrderStatus, ActionError> {
    let next = order.status.transition(change.trigger).map_err(|_| {
        ActionError::Rule(format!(
            "Aksi ini tidak tersedia untuk pesanan berstatus {}",
            order.status.label()
        ))
    })?;
    sqlx::query!(
        "UPDATE orders SET status = $2,
                completed_by_agency_at = CASE WHEN $2 = 'completed_by_agency' THEN now() ELSE completed_by_agency_at END,
                completed_at = CASE WHEN $2 = 'completed' THEN now() ELSE completed_at END,
                status_before_dispute = CASE WHEN $2 = 'disputed' THEN $3 ELSE status_before_dispute END
         WHERE id = $1",
        order.id,
        next.code(),
        (next == OrderStatus::Disputed).then(|| order.status.code())
    )
    .execute(&mut **tx)
    .await?;
    events::record(
        tx,
        NewEvent {
            order_id: order.id,
            event_type: change.event_type,
            from: Some(order.status),
            to: Some(next),
            actor: change.actor,
            description: change.description,
        },
    )
    .await?;
    audit::record(
        &mut **tx,
        AuditEntry {
            action: change.event_type,
            entity_type: "order",
            entity_id: order.id,
            actor_user_id: change.actor.user_id,
            actor_role: Some(change.actor.role),
            before: Some(json!({ "status": order.status.code() })),
            after: Some(json!({ "status": next.code() })),
        },
    )
    .await?;
    Ok(next)
}

pub(crate) async fn settle_escrow(
    tx: &mut Transaction<'_, Postgres>,
    order_id: i64,
    resolution: Resolution,
) -> Result<(), ActionError> {
    let current = sqlx::query_scalar!(
        "SELECT status FROM escrow_holds WHERE order_id = $1 FOR UPDATE",
        order_id
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| ActionError::Rule("Dana escrow untuk pesanan ini tidak ditemukan".into()))?;
    let next = current
        .parse::<EscrowStatus>()
        .and_then(|status| status.settle(resolution))
        .map_err(|_| ActionError::Rule("Dana escrow sudah diproses sebelumnya".into()))?;
    sqlx::query!(
        "UPDATE escrow_holds SET status = $2,
                released_at = CASE WHEN $2 IN ('released', 'split') THEN now() ELSE released_at END,
                refunded_at = CASE WHEN $2 IN ('refunded', 'split') THEN now() ELSE refunded_at END
         WHERE order_id = $1",
        order_id,
        next.code()
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub(crate) async fn release_to_agency(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    agency_amount: MoneyIdr,
    fee: MoneyIdr,
) -> Result<(), ActionError> {
    crate::ledger::post(
        tx,
        &ledger::full_release(order.id, &order.code, order.agency_id, agency_amount, fee),
    )
    .await?;
    queue_payout(tx, order, agency_amount).await
}

pub(crate) async fn queue_payout(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    amount: MoneyIdr,
) -> Result<(), ActionError> {
    if amount.is_zero() {
        return Ok(());
    }
    let bank = sqlx::query!(
        "SELECT b.id, b.bank_name, b.account_no, b.account_name FROM agencies a
         JOIN bank_accounts b ON b.id = a.primary_bank_account_id
         WHERE a.id = $1 AND b.verified_status = 'verified' AND b.deleted_at IS NULL",
        order.agency_id
    )
    .fetch_optional(&mut **tx)
    .await?;
    sqlx::query!(
        "INSERT INTO payouts (order_id, agency_id, bank_account_id, bank_name_snapshot, account_no_snapshot,
                account_name_snapshot, amount_idr, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'queued')",
        order.id,
        order.agency_id,
        bank.as_ref().map(|bank| bank.id),
        bank.as_ref().map(|bank| bank.bank_name.clone()),
        bank.as_ref().map(|bank| bank.account_no.clone()),
        bank.as_ref().map(|bank| bank.account_name.clone()),
        amount.amount()
    )
    .execute(&mut **tx)
    .await?;
    notifications::notify_admins(
        tx,
        PAYOUT_READY,
        json!({ "order_code": order.code, "amount": amount.amount(), "bank_ready": bank.is_some() }),
    )
    .await?;
    if bank.is_none() {
        notifications::notify(
            tx,
            order.agency_user_id,
            "bank_account_required",
            json!({ "order_code": order.code }),
        )
        .await?;
    }
    Ok(())
}

pub(crate) async fn queue_refund(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    dispute_id: i64,
    amount: MoneyIdr,
    reason: &str,
) -> Result<(), ActionError> {
    let bank = sqlx::query!(
        "SELECT b.id, b.bank_name, b.account_no, b.account_name FROM users u
         JOIN bank_accounts b ON b.id = u.primary_bank_account_id
         WHERE u.id = $1 AND b.verified_status = 'verified' AND b.deleted_at IS NULL",
        order.visitor_user_id
    )
    .fetch_optional(&mut **tx)
    .await?;
    sqlx::query!(
        "INSERT INTO refunds (order_id, dispute_id, payee_user_id, bank_account_id, bank_name_snapshot,
                account_no_snapshot, account_name_snapshot, amount_idr, status, reason)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'queued', $9)",
        order.id,
        dispute_id,
        order.visitor_user_id,
        bank.as_ref().map(|bank| bank.id),
        bank.as_ref().map(|bank| bank.bank_name.clone()),
        bank.as_ref().map(|bank| bank.account_no.clone()),
        bank.as_ref().map(|bank| bank.account_name.clone()),
        amount.amount(),
        reason
    )
    .execute(&mut **tx)
    .await?;
    notifications::notify_admins(
        tx,
        REFUND_READY,
        json!({ "order_code": order.code, "amount": amount.amount(), "bank_ready": bank.is_some() }),
    )
    .await?;
    if bank.is_none() {
        notifications::notify(
            tx,
            order.visitor_user_id,
            "bank_account_required",
            json!({ "order_code": order.code }),
        )
        .await?;
    }
    Ok(())
}

pub(crate) async fn notify_parties(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    kind: &str,
    data: Value,
) -> Result<(), sqlx::Error> {
    notifications::notify(tx, order.visitor_user_id, kind, data.clone()).await?;
    notifications::notify(tx, order.agency_user_id, kind, data).await
}

pub async fn start_work(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    code: &str,
) -> Result<(), ActionError> {
    agency_action(pool, agency_id, actor_user_id, code, AgencyAction::Start).await
}

pub async fn finish_work(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    code: &str,
) -> Result<(), ActionError> {
    agency_action(pool, agency_id, actor_user_id, code, AgencyAction::Finish).await
}

#[derive(Debug, Clone, Copy)]
enum AgencyAction {
    Start,
    Finish,
}

async fn agency_action(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    code: &str,
    action: AgencyAction,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let order = lock_order(&mut tx, OrderKey::AgencyCode(agency_id, code)).await?;
    let (trigger, event_type, description, kind) = match action {
        AgencyAction::Start => (
            OrderTrigger::AgencyStarted,
            "work_started",
            "Pekerjaan dimulai oleh agency",
            "work_started",
        ),
        AgencyAction::Finish => (
            OrderTrigger::AgencyFinished,
            "work_finished",
            "Agency menandai pekerjaan selesai, menunggu konfirmasi pengunjung",
            "work_finished",
        ),
    };
    let actor = Actor {
        user_id: Some(actor_user_id),
        role: "agency",
    };
    change_status(
        &mut tx,
        &order,
        Change {
            trigger,
            event_type,
            description,
            actor,
        },
    )
    .await?;
    notifications::notify(
        &mut tx,
        order.visitor_user_id,
        kind,
        json!({ "order_code": order.code }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn confirm_completion(
    pool: &PgPool,
    visitor_user_id: i64,
    code: &str,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let order = lock_order(&mut tx, OrderKey::VisitorCode(visitor_user_id, code)).await?;
    let actor = Actor {
        user_id: Some(visitor_user_id),
        role: "visitor",
    };
    let change = Change {
        trigger: OrderTrigger::VisitorConfirmed,
        event_type: "visitor_confirmed",
        description: "Pengunjung mengonfirmasi pekerjaan selesai",
        actor,
    };
    change_status(&mut tx, &order, change).await?;
    notifications::notify(
        &mut tx,
        order.agency_user_id,
        "visitor_confirmed",
        json!({ "order_code": order.code }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn auto_confirm_due(pool: &PgPool, after_hours: i32) -> Result<u64, DbError> {
    let due = sqlx::query_scalar!(
        "SELECT id FROM orders WHERE status = 'completed_by_agency'
         AND completed_by_agency_at <= now() - make_interval(hours => $1) ORDER BY id LIMIT 200",
        after_hours
    )
    .fetch_all(pool)
    .await?;
    let mut confirmed = 0;
    for order_id in due {
        let mut tx = pool.begin().await?;
        let Some(order) = lock_if_status(&mut tx, order_id, OrderStatus::CompletedByAgency).await?
        else {
            continue;
        };
        let change = Change {
            trigger: OrderTrigger::AutoConfirmed,
            event_type: "auto_confirmed",
            description: "Pekerjaan dianggap selesai otomatis karena tidak ada tanggapan pengunjung",
            actor: Actor::SYSTEM,
        };
        change_status(&mut tx, &order, change)
            .await
            .map_err(action_to_db)?;
        notify_parties(
            &mut tx,
            &order,
            "auto_confirmed",
            json!({ "order_code": order.code }),
        )
        .await?;
        tx.commit().await?;
        confirmed += 1;
    }
    Ok(confirmed)
}

pub async fn auto_release_due(pool: &PgPool, window_hours: i32) -> Result<u64, DbError> {
    let due = sqlx::query_scalar!(
        "SELECT o.id FROM orders o WHERE o.status = 'completed'
         AND o.completed_at <= now() - make_interval(hours => $1)
         AND NOT EXISTS (SELECT 1 FROM disputes d WHERE d.order_id = o.id AND d.status IN ('open', 'investigating'))
         ORDER BY o.id LIMIT 200",
        window_hours
    )
    .fetch_all(pool)
    .await?;
    let mut released = 0;
    for order_id in due {
        let mut tx = pool.begin().await?;
        let Some(order) = lock_if_status(&mut tx, order_id, OrderStatus::Completed).await? else {
            continue;
        };
        settle_escrow(&mut tx, order.id, Resolution::FullRelease)
            .await
            .map_err(action_to_db)?;
        release_to_agency(
            &mut tx,
            &order,
            money(order.subtotal_idr)?,
            money(order.platform_fee_idr)?,
        )
        .await
        .map_err(action_to_db)?;
        let change = Change {
            trigger: OrderTrigger::AutoReleased,
            event_type: "escrow_released",
            description: "Masa dispute berakhir, dana diteruskan ke antrean payout agency",
            actor: Actor::SYSTEM,
        };
        change_status(&mut tx, &order, change)
            .await
            .map_err(action_to_db)?;
        notifications::notify(
            &mut tx,
            order.agency_user_id,
            "payout_queued",
            json!({ "order_code": order.code }),
        )
        .await?;
        tx.commit().await?;
        released += 1;
    }
    Ok(released)
}

async fn lock_if_status(
    tx: &mut Transaction<'_, Postgres>,
    order_id: i64,
    expected: OrderStatus,
) -> Result<Option<LockedOrder>, DbError> {
    match lock_order(tx, OrderKey::Id(order_id)).await {
        Ok(order) if order.status == expected => Ok(Some(order)),
        Ok(_) | Err(ActionError::NotFound) => Ok(None),
        Err(error) => Err(action_to_db(error)),
    }
}

pub(crate) fn action_to_db(error: ActionError) -> DbError {
    match error {
        ActionError::Db(error) => error,
        ActionError::NotFound => DbError::InvalidData("data tidak ditemukan".into()),
        ActionError::Rule(message) => DbError::InvalidData(message),
    }
}
