use chrono::{DateTime, Duration, Utc};
use domain::dispute::{Decision, DecisionDraft, resolution_label, split_amounts};
use domain::ledger;
use domain::money::MoneyIdr;
use domain::status::{DisputeStatus, DisputeTrigger, OrderStatus, OrderTrigger, Resolution};
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::catalog::money;
use crate::error::{ActionError, DbError, violated_constraint};
use crate::events::Actor;
use crate::flow::{self, Change, LockedOrder, OrderKey};
use crate::notifications;

const ACTIVE_DISPUTE_CONSTRAINT: &str = "disputes_one_active_per_order";

#[derive(Debug, Clone)]
pub struct EvidenceUpload {
    pub file_path: String,
    pub mime_type: String,
    pub size_bytes: i64,
}

#[derive(Debug, Clone)]
pub struct NewDispute<'a> {
    pub visitor_user_id: i64,
    pub order_code: &'a str,
    pub complaint: &'a str,
    pub evidence: &'a [EvidenceUpload],
    pub window_hours: i64,
}

#[derive(Debug, Clone)]
pub struct DisputeRow {
    pub id: i64,
    pub order_code: String,
    pub status: String,
    pub decision: Option<String>,
    pub visitor_name: String,
    pub agency_name: String,
    pub worker_name: String,
    pub total_idr: i64,
    pub created_at: DateTime<Utc>,
}

impl DisputeRow {
    pub fn status_label(&self) -> &'static str {
        status_label(&self.status)
    }

    pub fn total(&self) -> MoneyIdr {
        MoneyIdr::new(self.total_idr).unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub struct EvidenceRow {
    pub file_path: String,
    pub mime_type: String,
    pub description: Option<String>,
}

impl EvidenceRow {
    pub fn is_image(&self) -> bool {
        self.mime_type.starts_with("image/")
    }
}

#[derive(Debug, Clone)]
pub struct DisputeDetail {
    pub id: i64,
    pub order_id: i64,
    pub order_code: String,
    pub order_status: String,
    pub status: String,
    pub complaint: String,
    pub decision: Option<String>,
    pub refund_amount_idr: i64,
    pub release_amount_idr: i64,
    pub resolution_note: Option<String>,
    pub visitor_name: String,
    pub visitor_email: String,
    pub agency_name: String,
    pub worker_name: String,
    pub total_idr: i64,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub evidence: Vec<EvidenceRow>,
}

impl DisputeDetail {
    pub fn status_label(&self) -> &'static str {
        status_label(&self.status)
    }

    pub fn is_active(&self) -> bool {
        self.status
            .parse::<DisputeStatus>()
            .is_ok_and(DisputeStatus::is_active)
    }

    pub fn is_open(&self) -> bool {
        self.status == DisputeStatus::Open.code()
    }

    pub fn total(&self) -> MoneyIdr {
        MoneyIdr::new(self.total_idr).unwrap_or_default()
    }

    pub fn decision_label(&self) -> &'static str {
        self.decision.as_deref().map_or("-", resolution_label)
    }

    pub fn refund_amount(&self) -> MoneyIdr {
        MoneyIdr::new(self.refund_amount_idr).unwrap_or_default()
    }

    pub fn release_amount(&self) -> MoneyIdr {
        MoneyIdr::new(self.release_amount_idr).unwrap_or_default()
    }

    pub fn order_status_label(&self) -> &'static str {
        crate::orders::status_label(&self.order_status)
    }
}

#[derive(Debug, Clone)]
pub struct DisputeSummary {
    pub status: String,
    pub decision: Option<String>,
    pub resolution_note: Option<String>,
}

impl DisputeSummary {
    pub fn status_label(&self) -> &'static str {
        status_label(&self.status)
    }

    pub fn decision_label(&self) -> &'static str {
        self.decision.as_deref().map_or("-", resolution_label)
    }
}

pub fn status_label(code: &str) -> &'static str {
    code.parse::<DisputeStatus>()
        .map_or("-", DisputeStatus::label)
}

pub async fn open(pool: &PgPool, dispute: NewDispute<'_>) -> Result<i64, ActionError> {
    let mut tx = pool.begin().await?;
    let order = flow::lock_order(
        &mut tx,
        OrderKey::VisitorCode(dispute.visitor_user_id, dispute.order_code),
    )
    .await?;
    if order.status == OrderStatus::Completed
        && order.completed_at.is_some_and(|completed| {
            completed + Duration::hours(dispute.window_hours) <= Utc::now()
        })
    {
        return Err(ActionError::Rule(
            "Masa pengajuan dispute untuk pesanan ini sudah berakhir".into(),
        ));
    }
    if !order.status.is_disputable() {
        return Err(ActionError::Rule(
            "Dispute tidak dapat diajukan untuk pesanan dengan status ini".into(),
        ));
    }
    let dispute_id = match insert_dispute(&mut tx, &order, &dispute).await {
        Ok(id) => id,
        Err(error) if violated_constraint(&error) == Some(ACTIVE_DISPUTE_CONSTRAINT) => {
            return Err(ActionError::Rule(
                "Pesanan ini sudah memiliki dispute yang aktif".into(),
            ));
        }
        Err(error) => return Err(error.into()),
    };
    let actor = Actor {
        user_id: Some(dispute.visitor_user_id),
        role: "visitor",
    };
    let change = Change {
        trigger: OrderTrigger::DisputeOpened,
        event_type: "dispute_opened",
        description: "Pengunjung mengajukan dispute",
        actor,
    };
    flow::change_status(&mut tx, &order, change).await?;
    let data = json!({
        "order_code": order.code,
        "dispute_id": dispute_id,
        "complaint": excerpt(dispute.complaint),
    });
    notifications::notify(
        &mut tx,
        order.agency_user_id,
        "dispute_opened",
        data.clone(),
    )
    .await?;
    notifications::notify_admins(&mut tx, "dispute_opened", data).await?;
    tx.commit().await?;
    Ok(dispute_id)
}

async fn insert_dispute(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    dispute: &NewDispute<'_>,
) -> Result<i64, sqlx::Error> {
    let dispute_id = sqlx::query_scalar!(
        "INSERT INTO disputes (order_id, opened_by_user_id, status, complaint) VALUES ($1, $2, 'open', $3) RETURNING id",
        order.id,
        dispute.visitor_user_id,
        dispute.complaint
    )
    .fetch_one(&mut **tx)
    .await?;
    for file in dispute.evidence {
        sqlx::query!(
            "INSERT INTO dispute_evidences (dispute_id, submitted_by_user_id, file_path, mime_type, size_bytes)
             VALUES ($1, $2, $3, $4, $5)",
            dispute_id,
            dispute.visitor_user_id,
            file.file_path,
            file.mime_type,
            file.size_bytes
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(dispute_id)
}

pub async fn list(
    pool: &PgPool,
    status: Option<DisputeStatus>,
) -> Result<Vec<DisputeRow>, DbError> {
    let status = status.map(DisputeStatus::code);
    let rows = sqlx::query_as!(
        DisputeRow,
        "SELECT d.id, o.code AS order_code, d.status, d.decision, u.name AS visitor_name, a.company_name AS agency_name,
                w.name AS worker_name, o.total_idr, d.created_at
         FROM disputes d
         JOIN orders o ON o.id = d.order_id
         JOIN users u ON u.id = o.visitor_user_id
         JOIN agencies a ON a.id = o.agency_id
         JOIN workers w ON w.id = o.worker_id
         WHERE ($1::text IS NULL OR d.status = $1)
         ORDER BY (d.status IN ('open', 'investigating')) DESC, d.created_at DESC",
        status
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find(pool: &PgPool, dispute_id: i64) -> Result<Option<DisputeDetail>, DbError> {
    let Some(row) = sqlx::query!(
        r#"SELECT d.id, d.order_id, o.code AS order_code, o.status AS order_status, d.status, d.complaint, d.decision,
                  d.refund_amount_idr, d.release_amount_idr, d.resolution_note, u.name AS visitor_name,
                  u.email::text AS "visitor_email!", a.company_name AS agency_name, w.name AS worker_name, o.total_idr,
                  d.created_at, d.resolved_at
           FROM disputes d
           JOIN orders o ON o.id = d.order_id
           JOIN users u ON u.id = o.visitor_user_id
           JOIN agencies a ON a.id = o.agency_id
           JOIN workers w ON w.id = o.worker_id
           WHERE d.id = $1"#,
        dispute_id
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    let evidence = sqlx::query_as!(
        EvidenceRow,
        "SELECT file_path, mime_type, description FROM dispute_evidences WHERE dispute_id = $1 ORDER BY id",
        dispute_id
    )
    .fetch_all(pool)
    .await?;
    Ok(Some(DisputeDetail {
        id: row.id,
        order_id: row.order_id,
        order_code: row.order_code,
        order_status: row.order_status,
        status: row.status,
        complaint: row.complaint,
        decision: row.decision,
        refund_amount_idr: row.refund_amount_idr,
        release_amount_idr: row.release_amount_idr,
        resolution_note: row.resolution_note,
        visitor_name: row.visitor_name,
        visitor_email: row.visitor_email,
        agency_name: row.agency_name,
        worker_name: row.worker_name,
        total_idr: row.total_idr,
        created_at: row.created_at,
        resolved_at: row.resolved_at,
        evidence,
    }))
}

pub async fn latest_for_order(
    pool: &PgPool,
    order_id: i64,
) -> Result<Option<DisputeSummary>, DbError> {
    let row = sqlx::query_as!(
        DisputeSummary,
        "SELECT status, decision, resolution_note FROM disputes WHERE order_id = $1 ORDER BY id DESC LIMIT 1",
        order_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn start_investigation(
    pool: &PgPool,
    dispute_id: i64,
    admin_user_id: i64,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let order_id = dispute_order_id(&mut tx, dispute_id).await?;
    let order = flow::lock_order(&mut tx, OrderKey::Id(order_id)).await?;
    let (current, _) = lock_dispute(&mut tx, dispute_id).await?;
    let next = transition(current, DisputeTrigger::StartInvestigation)?;
    sqlx::query!(
        "UPDATE disputes SET status = $2 WHERE id = $1",
        dispute_id,
        next.code()
    )
    .execute(&mut *tx)
    .await?;
    record_audit(
        &mut tx,
        "dispute_investigating",
        dispute_id,
        admin_user_id,
        json!({ "status": next.code() }),
    )
    .await?;
    flow::notify_parties(
        &mut tx,
        &order,
        "dispute_investigating",
        json!({ "order_code": order.code }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn decide(
    pool: &PgPool,
    dispute_id: i64,
    admin_user_id: i64,
    draft: &DecisionDraft,
    fallback_fee_bps: i64,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let order_id = dispute_order_id(&mut tx, dispute_id).await?;
    let order = flow::lock_order(&mut tx, OrderKey::Id(order_id)).await?;
    let (current, _) = lock_dispute(&mut tx, dispute_id).await?;
    let actor = Actor {
        user_id: Some(admin_user_id),
        role: "admin",
    };
    let amounts = match draft.decision {
        Decision::Reject => {
            reject(&mut tx, &order, dispute_id, current, actor, draft).await?;
            None
        }
        Decision::Resolve(resolution) => {
            let next = transition(current, DisputeTrigger::Resolve)?;
            let amounts = apply_resolution(
                &mut tx,
                &order,
                dispute_id,
                resolution,
                draft,
                fallback_fee_bps,
            )
            .await?;
            sqlx::query!(
                "UPDATE disputes SET status = $2, decision = $3, refund_amount_idr = $4, release_amount_idr = $5,
                        resolution_note = $6, resolved_by_user_id = $7, resolved_at = now()
                 WHERE id = $1",
                dispute_id,
                next.code(),
                draft.decision.code(),
                amounts.0.amount(),
                amounts.1.amount(),
                draft.note,
                admin_user_id
            )
            .execute(&mut *tx)
            .await?;
            let change = Change {
                trigger: OrderTrigger::DisputeResolved(resolution),
                event_type: "dispute_resolved",
                description: resolution_label(draft.decision.code()),
                actor,
            };
            flow::change_status(&mut tx, &order, change).await?;
            record_audit(
                &mut tx,
                "dispute_resolved",
                dispute_id,
                admin_user_id,
                json!({ "decision": draft.decision.code(), "refund": amounts.0.amount(), "release": amounts.1.amount() }),
            )
            .await?;
            Some(amounts)
        }
    };
    let data = json!({
        "order_code": order.code,
        "decision": draft.decision.code(),
        "refund": amounts.map(|amounts| amounts.0.amount()),
        "release": amounts.map(|amounts| amounts.1.amount()),
    });
    flow::notify_parties(&mut tx, &order, "dispute_decided", data).await?;
    tx.commit().await?;
    Ok(())
}

async fn reject(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    dispute_id: i64,
    current: DisputeStatus,
    actor: Actor<'_>,
    draft: &DecisionDraft,
) -> Result<(), ActionError> {
    let next = transition(current, DisputeTrigger::Reject)?;
    let previous = order
        .status_before_dispute
        .as_deref()
        .and_then(|code| code.parse::<OrderStatus>().ok())
        .ok_or_else(|| {
            ActionError::Rule("Status pesanan sebelum dispute tidak diketahui".into())
        })?;
    sqlx::query!(
        "UPDATE disputes SET status = $2, resolution_note = $3, resolved_by_user_id = $4, resolved_at = now() WHERE id = $1",
        dispute_id,
        next.code(),
        draft.note,
        actor.user_id
    )
    .execute(&mut **tx)
    .await?;
    let change = Change {
        trigger: OrderTrigger::DisputeRejected(previous),
        event_type: "dispute_rejected",
        description: "Dispute ditolak admin, pesanan kembali ke status sebelumnya",
        actor,
    };
    flow::change_status(tx, order, change).await?;
    sqlx::query!(
        "UPDATE orders SET status_before_dispute = NULL,
                completed_at = CASE WHEN status = 'completed' THEN now() ELSE completed_at END
         WHERE id = $1",
        order.id
    )
    .execute(&mut **tx)
    .await?;
    if let Some(admin) = actor.user_id {
        record_audit(
            tx,
            "dispute_rejected",
            dispute_id,
            admin,
            json!({ "note": draft.note }),
        )
        .await?;
    }
    Ok(())
}

async fn apply_resolution(
    tx: &mut Transaction<'_, Postgres>,
    order: &LockedOrder,
    dispute_id: i64,
    resolution: Resolution,
    draft: &DecisionDraft,
    fallback_fee_bps: i64,
) -> Result<(MoneyIdr, MoneyIdr), ActionError> {
    let total = order.total()?;
    flow::settle_escrow(tx, order.id, resolution).await?;
    match resolution {
        Resolution::FullRefund => {
            crate::ledger::post(
                tx,
                &ledger::full_refund(order.id, &order.code, order.visitor_user_id, total),
            )
            .await?;
            flow::queue_refund(tx, order, dispute_id, total, &draft.note).await?;
            Ok((total, MoneyIdr::ZERO))
        }
        Resolution::FullRelease => {
            let agency = money(order.subtotal_idr)?;
            let fee = money(order.platform_fee_idr)?;
            flow::release_to_agency(tx, order, agency, fee).await?;
            Ok((MoneyIdr::ZERO, total))
        }
        Resolution::Partial => {
            let fee_bps = contract_fee_bps(tx, order.id)
                .await?
                .unwrap_or(fallback_fee_bps);
            let split = split_amounts(total, draft.refund_amount, fee_bps)
                .map_err(|error| ActionError::Rule(error.to_string()))?;
            crate::ledger::post(
                tx,
                &ledger::split(
                    order.id,
                    &order.code,
                    order.visitor_user_id,
                    order.agency_id,
                    split,
                ),
            )
            .await?;
            flow::queue_refund(tx, order, dispute_id, split.refund, &draft.note).await?;
            flow::queue_payout(tx, order, split.agency).await?;
            let release = MoneyIdr::new(total.amount() - split.refund.amount())
                .map_err(|error| ActionError::Rule(error.to_string()))?;
            Ok((split.refund, release))
        }
    }
}

async fn contract_fee_bps(
    tx: &mut Transaction<'_, Postgres>,
    order_id: i64,
) -> Result<Option<i64>, sqlx::Error> {
    let fee = sqlx::query_scalar!(
        r#"SELECT (ct.pricing_snapshot->>'fee_bps')::bigint AS "fee_bps" FROM orders o
           JOIN contracts ct ON ct.id = o.contract_id WHERE o.id = $1"#,
        order_id
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(fee)
}

pub(crate) async fn dispute_order_id(
    tx: &mut Transaction<'_, Postgres>,
    dispute_id: i64,
) -> Result<i64, ActionError> {
    sqlx::query_scalar!("SELECT order_id FROM disputes WHERE id = $1", dispute_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(ActionError::NotFound)
}

pub(crate) async fn lock_dispute(
    tx: &mut Transaction<'_, Postgres>,
    dispute_id: i64,
) -> Result<(DisputeStatus, Option<String>), ActionError> {
    let row = sqlx::query!(
        "SELECT status, decision FROM disputes WHERE id = $1 FOR UPDATE",
        dispute_id
    )
    .fetch_one(&mut **tx)
    .await?;
    let status = row
        .status
        .parse::<DisputeStatus>()
        .map_err(|error| ActionError::Rule(error.to_string()))?;
    Ok((status, row.decision))
}

fn transition(
    current: DisputeStatus,
    trigger: DisputeTrigger,
) -> Result<DisputeStatus, ActionError> {
    current.transition(trigger).map_err(|_| {
        ActionError::Rule(format!(
            "Dispute berstatus {} tidak dapat diproses",
            current.label()
        ))
    })
}

pub(crate) async fn record_audit(
    tx: &mut Transaction<'_, Postgres>,
    action: &str,
    dispute_id: i64,
    admin_user_id: i64,
    after: serde_json::Value,
) -> Result<(), sqlx::Error> {
    audit::record(
        &mut **tx,
        AuditEntry {
            action,
            entity_type: "dispute",
            entity_id: dispute_id,
            actor_user_id: Some(admin_user_id),
            actor_role: Some("admin"),
            before: None,
            after: Some(after),
        },
    )
    .await
}

const COMPLAINT_EXCERPT_CHARS: usize = 160;

fn excerpt(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= COMPLAINT_EXCERPT_CHARS {
        return trimmed.to_owned();
    }
    let cut: String = trimmed.chars().take(COMPLAINT_EXCERPT_CHARS).collect();
    format!("{}…", cut.trim_end())
}
