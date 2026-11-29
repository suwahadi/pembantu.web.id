use chrono::{DateTime, NaiveDate, Utc};
use domain::money::MoneyIdr;
use domain::status::{OrderStatus, OrderTrigger, PaymentStatus};
use domain::worker::PricingType;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::audit::{self, AuditEntry};
use crate::error::{ActionError, DbError};
use crate::events::{self, Actor, NewEvent, OrderEventRow};

#[derive(Debug, Clone)]
pub struct OrderRow {
    pub code: String,
    pub status: String,
    pub worker_name: String,
    pub agency_name: String,
    pub category_name: String,
    pub total_idr: i64,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
}

impl OrderRow {
    pub fn total(&self) -> MoneyIdr {
        MoneyIdr::new(self.total_idr).unwrap_or_default()
    }

    pub fn status_label(&self) -> &'static str {
        status_label(&self.status)
    }

    pub fn is_pending_payment(&self) -> bool {
        self.status == OrderStatus::PendingPayment.code()
    }
}

#[derive(Debug, Clone)]
pub struct ActivePayment {
    pub midtrans_order_id: String,
    pub method: String,
    pub status: String,
    pub instruction: Option<Value>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct OrderDetail {
    pub id: i64,
    pub code: String,
    pub status: String,
    pub visitor_user_id: i64,
    pub visitor_name: String,
    pub visitor_email: String,
    pub visitor_phone: String,
    pub agency_name: String,
    pub worker_public_id: String,
    pub worker_name: String,
    pub worker_photo: Option<String>,
    pub category_name: String,
    pub contract_no: String,
    pub scheme: String,
    pub city: Option<String>,
    pub location_address: String,
    pub scope_of_work: String,
    pub work_days: Option<String>,
    pub work_hours: Option<String>,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
    pub pricing_snapshot: Value,
    pub subtotal_idr: i64,
    pub platform_fee_idr: i64,
    pub total_idr: i64,
    pub created_at: DateTime<Utc>,
    pub completed_by_agency_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub payment: Option<ActivePayment>,
    pub events: Vec<OrderEventRow>,
}

impl OrderDetail {
    pub fn period_text(&self) -> String {
        domain::datetime::format_period(self.start_date, self.end_date)
    }

    pub fn total(&self) -> MoneyIdr {
        MoneyIdr::new(self.total_idr).unwrap_or_default()
    }

    pub fn order_status(&self) -> Option<OrderStatus> {
        self.status.parse().ok()
    }

    pub fn status_label(&self) -> &'static str {
        status_label(&self.status)
    }

    pub fn is_pending_payment(&self) -> bool {
        self.order_status() == Some(OrderStatus::PendingPayment)
    }

    pub fn scheme_label(&self) -> &'static str {
        self.scheme
            .parse::<PricingType>()
            .map_or("-", PricingType::label)
    }

    pub fn unit_count(&self) -> i64 {
        self.pricing_snapshot
            .get("unit_count")
            .and_then(Value::as_i64)
            .unwrap_or(0)
    }

    pub fn snapshot_money(&self, key: &str) -> MoneyIdr {
        self.pricing_snapshot
            .get(key)
            .and_then(Value::as_i64)
            .and_then(|amount| MoneyIdr::new(amount).ok())
            .unwrap_or_default()
    }

    pub fn can_open_dispute(&self, window_hours: i64, now: DateTime<Utc>) -> bool {
        match self.order_status() {
            Some(OrderStatus::Completed) => self
                .completed_at
                .is_some_and(|completed| completed + chrono::Duration::hours(window_hours) > now),
            Some(status) => status.is_disputable(),
            None => false,
        }
    }

    pub fn dispute_deadline(&self, window_hours: i64) -> Option<DateTime<Utc>> {
        (self.order_status() == Some(OrderStatus::Completed))
            .then(|| {
                self.completed_at
                    .map(|completed| completed + chrono::Duration::hours(window_hours))
            })
            .flatten()
    }

    pub fn is_status(&self, code: &str) -> bool {
        self.status == code
    }

    pub fn has_pending_charge(&self) -> bool {
        self.payment
            .as_ref()
            .is_some_and(|payment| payment.status == PaymentStatus::Pending.code())
    }
}

pub fn status_label(code: &str) -> &'static str {
    code.parse::<OrderStatus>().map_or("-", OrderStatus::label)
}

pub async fn list_for_visitor(
    pool: &PgPool,
    visitor_user_id: i64,
) -> Result<Vec<OrderRow>, DbError> {
    let rows = sqlx::query_as!(
        OrderRow,
        "SELECT o.code, o.status, w.name AS worker_name, a.company_name AS agency_name, c.name AS category_name,
                o.total_idr, o.start_date, o.end_date, o.created_at
         FROM orders o
         JOIN workers w ON w.id = o.worker_id
         JOIN agencies a ON a.id = o.agency_id
         JOIN service_categories c ON c.id = o.category_id
         WHERE o.visitor_user_id = $1 ORDER BY o.created_at DESC",
        visitor_user_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Visitor(i64),
    Agency(i64),
    Admin,
}

impl Scope {
    fn visitor(self) -> Option<i64> {
        match self {
            Scope::Visitor(id) => Some(id),
            Scope::Agency(_) | Scope::Admin => None,
        }
    }

    fn agency(self) -> Option<i64> {
        match self {
            Scope::Agency(id) => Some(id),
            Scope::Visitor(_) | Scope::Admin => None,
        }
    }
}

pub async fn list_for_agency(
    pool: &PgPool,
    agency_id: i64,
    status: Option<OrderStatus>,
) -> Result<Vec<OrderRow>, DbError> {
    let status = status.map(OrderStatus::code);
    let rows = sqlx::query_as!(
        OrderRow,
        "SELECT o.code, o.status, w.name AS worker_name, u.name AS agency_name, c.name AS category_name,
                o.total_idr, o.start_date, o.end_date, o.created_at
         FROM orders o
         JOIN workers w ON w.id = o.worker_id
         JOIN users u ON u.id = o.visitor_user_id
         JOIN service_categories c ON c.id = o.category_id
         WHERE o.agency_id = $1 AND ($2::text IS NULL OR o.status = $2)
         ORDER BY o.created_at DESC",
        agency_id,
        status
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_for_visitor(
    pool: &PgPool,
    visitor_user_id: i64,
    code: &str,
) -> Result<Option<OrderDetail>, DbError> {
    find(pool, Scope::Visitor(visitor_user_id), code).await
}

pub async fn find(pool: &PgPool, scope: Scope, code: &str) -> Result<Option<OrderDetail>, DbError> {
    let Some(row) = sqlx::query!(
        r#"SELECT o.id, o.code, o.status, o.visitor_user_id, u.name AS visitor_name, u.email::text AS "visitor_email!",
                  u.phone AS visitor_phone, a.company_name AS agency_name, w.public_id AS worker_public_id,
                  w.name AS worker_name, w.photo_path AS worker_photo, c.name AS category_name, ct.contract_no,
                  ct.scheme, l.city AS "city?", ct.location_address, ct.scope_of_work, ct.work_days, ct.work_hours,
                  o.start_date, o.end_date, ct.pricing_snapshot, o.subtotal_idr, o.platform_fee_idr, o.total_idr,
                  o.created_at, o.completed_by_agency_at, o.completed_at
           FROM orders o
           JOIN users u ON u.id = o.visitor_user_id
           JOIN agencies a ON a.id = o.agency_id
           JOIN workers w ON w.id = o.worker_id
           JOIN service_categories c ON c.id = o.category_id
           JOIN contracts ct ON ct.id = o.contract_id
           LEFT JOIN locations l ON l.id = ct.location_id
           WHERE ($1::bigint IS NULL OR o.visitor_user_id = $1) AND ($2::bigint IS NULL OR o.agency_id = $2)
             AND o.code = $3"#,
        scope.visitor(),
        scope.agency(),
        code
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    Ok(Some(OrderDetail {
        id: row.id,
        code: row.code,
        status: row.status,
        visitor_user_id: row.visitor_user_id,
        visitor_name: row.visitor_name,
        visitor_email: row.visitor_email,
        visitor_phone: row.visitor_phone,
        agency_name: row.agency_name,
        worker_public_id: row.worker_public_id,
        worker_name: row.worker_name,
        worker_photo: row.worker_photo,
        category_name: row.category_name,
        contract_no: row.contract_no,
        scheme: row.scheme,
        city: row.city,
        location_address: row.location_address,
        scope_of_work: row.scope_of_work,
        work_days: row.work_days,
        work_hours: row.work_hours,
        start_date: row.start_date,
        end_date: row.end_date,
        pricing_snapshot: row.pricing_snapshot,
        subtotal_idr: row.subtotal_idr,
        platform_fee_idr: row.platform_fee_idr,
        total_idr: row.total_idr,
        created_at: row.created_at,
        completed_by_agency_at: row.completed_by_agency_at,
        completed_at: row.completed_at,
        payment: active_payment(pool, row.id).await?,
        events: events::timeline(pool, row.id).await?,
    }))
}

pub async fn active_payment(
    pool: &PgPool,
    order_id: i64,
) -> Result<Option<ActivePayment>, DbError> {
    let row = sqlx::query_as!(
        ActivePayment,
        r#"SELECT pa.midtrans_order_id, pa.payment_type AS method, pa.status, pa.response_payload AS instruction, pa.expires_at
           FROM payments p JOIN payment_attempts pa ON pa.id = p.active_attempt_id
           WHERE p.order_id = $1"#,
        order_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn cancel_by_visitor(
    pool: &PgPool,
    visitor_user_id: i64,
    code: &str,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let order = sqlx::query!(
        "SELECT id, status FROM orders WHERE visitor_user_id = $1 AND code = $2 FOR UPDATE",
        visitor_user_id,
        code
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    let from = order
        .status
        .parse::<OrderStatus>()
        .map_err(|error| ActionError::Rule(error.to_string()))?;
    let to = from
        .transition(OrderTrigger::VisitorCancelled)
        .map_err(|_| ActionError::Rule("Pesanan ini sudah tidak dapat dibatalkan".into()))?;
    sqlx::query!(
        "UPDATE orders SET status = $2, cancelled_at = now() WHERE id = $1",
        order.id,
        to.code()
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE payment_attempts SET status = 'cancel', processed_at = now()
         WHERE order_id = $1 AND status IN ('initiated', 'pending')",
        order.id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("UPDATE payments SET status = 'cancel' WHERE order_id = $1 AND status IN ('initiated', 'pending')", order.id)
        .execute(&mut *tx)
        .await?;
    let actor = Actor {
        user_id: Some(visitor_user_id),
        role: "visitor",
    };
    events::record(
        &mut tx,
        NewEvent {
            order_id: order.id,
            event_type: "order_cancelled",
            from: Some(from),
            to: Some(to),
            actor,
            description: "Pesanan dibatalkan oleh pengunjung",
        },
    )
    .await?;
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "order_cancelled_by_visitor",
            entity_type: "order",
            entity_id: order.id,
            actor_user_id: Some(visitor_user_id),
            actor_role: Some("visitor"),
            before: Some(json!({ "status": from.code() })),
            after: Some(json!({ "status": to.code() })),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
