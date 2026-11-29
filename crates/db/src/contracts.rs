use chrono::{DateTime, NaiveDate, Utc};
use domain::checkout::{CheckoutDraft, STANDARD_TERMS};
use domain::codes::{self, CONTRACT_PREFIX, ORDER_PREFIX};
use domain::money::MoneyIdr;
use domain::pricing::{PriceQuote, PricingRule};
use domain::status::{ContractStatus, ContractTrigger, OrderStatus};
use domain::worker::PricingType;
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::catalog::money;
use crate::error::{ActionError, DbError, violated_constraint};
use crate::events::{self, Actor, NewEvent};
use crate::notifications;

const CODE_ATTEMPTS: usize = 5;
const CONTRACT_NO_CONSTRAINT: &str = "contracts_contract_no_key";
const ORDER_CODE_CONSTRAINT: &str = "orders_code_key";

#[derive(Debug, Clone)]
pub struct CheckoutPricing {
    pub rule: PricingRule,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct CheckoutArea {
    pub location_id: i64,
    pub city: String,
    pub additional_fee: MoneyIdr,
}

#[derive(Debug, Clone)]
pub struct CheckoutWorker {
    pub id: i64,
    pub public_id: String,
    pub name: String,
    pub photo_path: Option<String>,
    pub category_id: i64,
    pub category_name: String,
    pub agency_id: i64,
    pub agency_user_id: i64,
    pub agency_name: String,
    pub pricings: Vec<CheckoutPricing>,
    pub areas: Vec<CheckoutArea>,
}

impl CheckoutWorker {
    pub fn schemes(&self) -> Vec<PricingType> {
        self.pricings
            .iter()
            .map(|pricing| pricing.rule.pricing_type)
            .collect()
    }

    pub fn area_location_ids(&self) -> Vec<i64> {
        self.areas.iter().map(|area| area.location_id).collect()
    }

    pub fn rule_for(&self, scheme: PricingType) -> Option<PricingRule> {
        self.pricings
            .iter()
            .find(|pricing| pricing.rule.pricing_type == scheme)
            .map(|pricing| pricing.rule)
    }

    pub fn area_fee(&self, location_id: i64) -> MoneyIdr {
        self.areas
            .iter()
            .find(|area| area.location_id == location_id)
            .map_or(MoneyIdr::ZERO, |area| area.additional_fee)
    }

    pub fn default_scheme(&self) -> Option<PricingType> {
        self.pricings
            .iter()
            .find(|pricing| pricing.is_default)
            .or_else(|| self.pricings.first())
            .map(|pricing| pricing.rule.pricing_type)
    }

    pub fn initial(&self) -> String {
        self.name
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub struct ContractRow {
    pub contract_no: String,
    pub status: String,
    pub visitor_name: String,
    pub agency_name: String,
    pub worker_name: String,
    pub worker_public_id: String,
    pub category_name: String,
    pub city: Option<String>,
    pub scheme: String,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
    pub work_days: Option<String>,
    pub work_hours: Option<String>,
    pub location_address: String,
    pub scope_of_work: String,
    pub total_idr: i64,
    pub rejected_reason: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl ContractRow {
    pub fn period_text(&self) -> String {
        domain::datetime::format_period(self.start_date, self.end_date)
    }

    pub fn total(&self) -> MoneyIdr {
        MoneyIdr::new(self.total_idr).unwrap_or_default()
    }

    pub fn scheme_label(&self) -> &'static str {
        self.scheme
            .parse::<PricingType>()
            .map_or("-", PricingType::label)
    }

    pub fn status_label(&self) -> &'static str {
        self.status
            .parse::<ContractStatus>()
            .map_or("-", ContractStatus::label)
    }
}

#[derive(Debug, Clone)]
pub struct NewContract<'a> {
    pub visitor_user_id: i64,
    pub worker: &'a CheckoutWorker,
    pub draft: &'a CheckoutDraft,
    pub quote: &'a PriceQuote,
    pub fee_bps: i64,
    pub expires_at: DateTime<Utc>,
    pub today: NaiveDate,
}

pub async fn find_checkout_worker(
    pool: &PgPool,
    public_id: &str,
) -> Result<Option<CheckoutWorker>, DbError> {
    let Some(row) = sqlx::query!(
        "SELECT w.id, w.public_id, w.name, w.photo_path, w.category_id, c.name AS category_name,
                a.id AS agency_id, a.user_id AS agency_user_id, a.company_name AS agency_name
         FROM workers w
         JOIN agencies a ON a.id = w.agency_id
         JOIN service_categories c ON c.id = w.category_id
         WHERE w.public_id = $1 AND w.is_active AND w.is_available AND w.verification_status = 'verified'
           AND a.verification_status = 'verified'",
        public_id
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    Ok(Some(CheckoutWorker {
        id: row.id,
        public_id: row.public_id,
        name: row.name,
        photo_path: row.photo_path,
        category_id: row.category_id,
        category_name: row.category_name,
        agency_id: row.agency_id,
        agency_user_id: row.agency_user_id,
        agency_name: row.agency_name,
        pricings: checkout_pricings(pool, row.id).await?,
        areas: checkout_areas(pool, row.id).await?,
    }))
}

async fn checkout_pricings(pool: &PgPool, worker_id: i64) -> Result<Vec<CheckoutPricing>, DbError> {
    let rows = sqlx::query!(
        "SELECT pricing_type, price_idr, min_order_amount_idr, min_duration, max_duration, is_default
         FROM worker_service_pricings WHERE worker_id = $1 AND is_active ORDER BY is_default DESC, sort_order",
        worker_id
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(CheckoutPricing {
                rule: PricingRule {
                    pricing_type: row.pricing_type.parse().map_err(
                        |error: domain::worker::UnknownValue| {
                            DbError::InvalidData(error.to_string())
                        },
                    )?,
                    unit_price: money(row.price_idr)?,
                    min_order: money(row.min_order_amount_idr)?,
                    min_duration: row.min_duration,
                    max_duration: row.max_duration,
                },
                is_default: row.is_default,
            })
        })
        .collect()
}

async fn checkout_areas(pool: &PgPool, worker_id: i64) -> Result<Vec<CheckoutArea>, DbError> {
    let rows = sqlx::query!(
        "SELECT wa.location_id, l.city, wa.additional_fee_idr FROM worker_service_areas wa
         JOIN locations l ON l.id = wa.location_id
         WHERE wa.worker_id = $1 AND wa.is_active ORDER BY wa.is_primary DESC, l.city",
        worker_id
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(CheckoutArea {
                location_id: row.location_id,
                city: row.city,
                additional_fee: money(row.additional_fee_idr)?,
            })
        })
        .collect()
}

pub async fn create_signed(
    pool: &PgPool,
    contract: NewContract<'_>,
) -> Result<String, ActionError> {
    if contract.visitor_user_id == contract.worker.agency_user_id {
        return Err(ActionError::Rule(
            "Anda tidak dapat memesan tenaga kerja dari agency sendiri".into(),
        ));
    }
    let status = ContractStatus::Draft
        .transition(ContractTrigger::VisitorSigned)
        .map_err(|error| ActionError::Rule(error.to_string()))?;
    let mut last_error = None;
    for _ in 0..CODE_ATTEMPTS {
        let contract_no = codes::generate(CONTRACT_PREFIX, contract.today);
        match insert_contract(pool, &contract, &contract_no, status).await {
            Ok(()) => return Ok(contract_no),
            Err(error) if violated_constraint(&error) == Some(CONTRACT_NO_CONSTRAINT) => {
                last_error = Some(error)
            }
            Err(error) => return Err(error.into()),
        }
    }
    Err(last_error.map_or_else(
        || ActionError::Rule("Gagal membuat nomor kontrak".into()),
        ActionError::from,
    ))
}

async fn insert_contract(
    pool: &PgPool,
    contract: &NewContract<'_>,
    contract_no: &str,
    status: ContractStatus,
) -> Result<(), sqlx::Error> {
    let quote = contract.quote;
    let draft = contract.draft;
    let snapshot = json!({
        "pricing_type": quote.pricing_type.code(),
        "unit_count": quote.unit_count,
        "unit_price": quote.unit_price.amount(),
        "service_subtotal": quote.service_subtotal.amount(),
        "area_fee": quote.area_fee.amount(),
        "total": quote.total.amount(),
        "platform_fee": quote.platform_fee.amount(),
        "agency_amount": quote.agency_amount.amount(),
        "fee_bps": contract.fee_bps,
    });
    let mut tx = pool.begin().await?;
    let contract_id = sqlx::query_scalar!(
        "INSERT INTO contracts (contract_no, visitor_user_id, agency_id, worker_id, category_id, location_id, status,
                scheme, start_date, end_date, work_days, work_hours, location_address, scope_of_work,
                terms_conditions, pricing_snapshot, total_idr, platform_fee_idr, visitor_signed_at, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, now(), $19)
         RETURNING id",
        contract_no,
        contract.visitor_user_id,
        contract.worker.agency_id,
        contract.worker.id,
        contract.worker.category_id,
        draft.location_id,
        status.code(),
        draft.scheme.code(),
        draft.start_date,
        draft.end_date,
        draft.work_days,
        draft.work_hours,
        draft.work_address,
        draft.scope_of_work,
        STANDARD_TERMS,
        snapshot,
        quote.total.amount(),
        quote.platform_fee.amount(),
        contract.expires_at
    )
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "contract_signed_by_visitor",
            entity_type: "contract",
            entity_id: contract_id,
            actor_user_id: Some(contract.visitor_user_id),
            actor_role: Some("visitor"),
            before: None,
            after: Some(json!({ "contract_no": contract_no, "total": quote.total.amount() })),
        },
    )
    .await?;
    notifications::notify(
        &mut tx,
        contract.worker.agency_user_id,
        "contract_awaiting_agency",
        json!({ "contract_no": contract_no, "worker": contract.worker.name }),
    )
    .await?;
    tx.commit().await
}

pub async fn list_for_agency(
    pool: &PgPool,
    agency_id: i64,
    status: ContractStatus,
) -> Result<Vec<ContractRow>, DbError> {
    let rows = sqlx::query_as!(
        ContractRow,
        r#"SELECT ct.contract_no, ct.status, u.name AS visitor_name, a.company_name AS agency_name,
                  w.name AS worker_name, w.public_id AS worker_public_id, c.name AS category_name, l.city AS "city?",
                  ct.scheme, ct.start_date, ct.end_date, ct.work_days, ct.work_hours, ct.location_address,
                  ct.scope_of_work, ct.total_idr, ct.rejected_reason, ct.expires_at, ct.created_at
           FROM contracts ct
           JOIN users u ON u.id = ct.visitor_user_id
           JOIN agencies a ON a.id = ct.agency_id
           JOIN workers w ON w.id = ct.worker_id
           JOIN service_categories c ON c.id = ct.category_id
           LEFT JOIN locations l ON l.id = ct.location_id
           WHERE ct.agency_id = $1 AND ct.status = $2
           ORDER BY ct.created_at DESC"#,
        agency_id,
        status.code()
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_open_for_visitor(
    pool: &PgPool,
    visitor_user_id: i64,
) -> Result<Vec<ContractRow>, DbError> {
    let rows = sqlx::query_as!(
        ContractRow,
        r#"SELECT ct.contract_no, ct.status, u.name AS visitor_name, a.company_name AS agency_name,
                  w.name AS worker_name, w.public_id AS worker_public_id, c.name AS category_name, l.city AS "city?",
                  ct.scheme, ct.start_date, ct.end_date, ct.work_days, ct.work_hours, ct.location_address,
                  ct.scope_of_work, ct.total_idr, ct.rejected_reason, ct.expires_at, ct.created_at
           FROM contracts ct
           JOIN users u ON u.id = ct.visitor_user_id
           JOIN agencies a ON a.id = ct.agency_id
           JOIN workers w ON w.id = ct.worker_id
           JOIN service_categories c ON c.id = ct.category_id
           LEFT JOIN locations l ON l.id = ct.location_id
           WHERE ct.visitor_user_id = $1 AND ct.status IN ('signed_by_visitor', 'rejected', 'expired')
             AND NOT EXISTS (SELECT 1 FROM orders o WHERE o.contract_id = ct.id)
           ORDER BY ct.created_at DESC"#,
        visitor_user_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn agency_sign(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    contract_no: &str,
    today: NaiveDate,
) -> Result<String, ActionError> {
    let mut last_error = None;
    for _ in 0..CODE_ATTEMPTS {
        let order_code = codes::generate(ORDER_PREFIX, today);
        match try_agency_sign(pool, agency_id, actor_user_id, contract_no, &order_code).await {
            Ok(()) => return Ok(order_code),
            Err(ActionError::Db(DbError::Sqlx(error)))
                if violated_constraint(&error) == Some(ORDER_CODE_CONSTRAINT) =>
            {
                last_error = Some(error);
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.map_or_else(
        || ActionError::Rule("Gagal membuat kode order".into()),
        ActionError::from,
    ))
}

async fn try_agency_sign(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    contract_no: &str,
    order_code: &str,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let contract = lock_contract(&mut tx, agency_id, contract_no).await?;
    let next = transition(&contract.status, ContractTrigger::AgencySigned)?;
    if contract
        .expires_at
        .is_some_and(|expires_at| expires_at <= Utc::now())
    {
        return Err(ActionError::Rule(
            "Kontrak sudah melewati batas waktu persetujuan".into(),
        ));
    }
    sqlx::query!(
        "UPDATE contracts SET status = $2, agency_signed_at = now() WHERE id = $1",
        contract.id,
        next.code()
    )
    .execute(&mut *tx)
    .await?;
    let agency_amount = contract.total_idr - contract.platform_fee_idr;
    let order_id = sqlx::query_scalar!(
        "INSERT INTO orders (code, contract_id, visitor_user_id, agency_id, worker_id, category_id, status, start_date,
                end_date, subtotal_idr, platform_fee_idr, total_idr)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING id",
        order_code,
        contract.id,
        contract.visitor_user_id,
        agency_id,
        contract.worker_id,
        contract.category_id,
        OrderStatus::PendingPayment.code(),
        contract.start_date,
        contract.end_date,
        agency_amount,
        contract.platform_fee_idr,
        contract.total_idr
    )
    .fetch_one(&mut *tx)
    .await?;
    let actor = Actor {
        user_id: Some(actor_user_id),
        role: "agency",
    };
    events::record(
        &mut tx,
        NewEvent {
            order_id,
            event_type: "order_created",
            from: None,
            to: Some(OrderStatus::PendingPayment),
            actor,
            description: "Kontrak disetujui agency, order menunggu pembayaran",
        },
    )
    .await?;
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "contract_signed_by_agency",
            entity_type: "contract",
            entity_id: contract.id,
            actor_user_id: Some(actor_user_id),
            actor_role: Some("agency"),
            before: Some(json!({ "status": contract.status })),
            after: Some(json!({ "status": next.code(), "order_code": order_code })),
        },
    )
    .await?;
    notifications::notify(
        &mut tx,
        contract.visitor_user_id,
        "contract_signed",
        json!({ "contract_no": contract_no, "order_code": order_code }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn agency_reject(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    contract_no: &str,
    reason: &str,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    let contract = lock_contract(&mut tx, agency_id, contract_no).await?;
    let next = transition(&contract.status, ContractTrigger::AgencyRejected)?;
    sqlx::query!(
        "UPDATE contracts SET status = $2, rejected_reason = $3 WHERE id = $1",
        contract.id,
        next.code(),
        reason
    )
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "contract_rejected_by_agency",
            entity_type: "contract",
            entity_id: contract.id,
            actor_user_id: Some(actor_user_id),
            actor_role: Some("agency"),
            before: Some(json!({ "status": contract.status })),
            after: Some(json!({ "status": next.code(), "reason": reason })),
        },
    )
    .await?;
    notifications::notify(
        &mut tx,
        contract.visitor_user_id,
        "contract_rejected",
        json!({ "contract_no": contract_no, "reason": reason }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn expire_due(pool: &PgPool) -> Result<u64, DbError> {
    let mut tx = pool.begin().await?;
    let expired = sqlx::query!(
        "UPDATE contracts SET status = 'expired'
         WHERE id IN (
             SELECT id FROM contracts
             WHERE status IN ('draft', 'signed_by_visitor') AND expires_at IS NOT NULL AND expires_at <= now()
             FOR UPDATE SKIP LOCKED)
         RETURNING id, contract_no, visitor_user_id"
    )
    .fetch_all(&mut *tx)
    .await?;
    for contract in &expired {
        audit::record(
            &mut *tx,
            AuditEntry {
                action: "contract_expired",
                entity_type: "contract",
                entity_id: contract.id,
                actor_user_id: None,
                actor_role: Some("system"),
                before: None,
                after: Some(json!({ "status": "expired" })),
            },
        )
        .await?;
        notifications::notify(
            &mut tx,
            contract.visitor_user_id,
            "contract_expired",
            json!({ "contract_no": contract.contract_no }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(u64::try_from(expired.len()).unwrap_or(u64::MAX))
}

struct LockedContract {
    id: i64,
    status: String,
    visitor_user_id: i64,
    worker_id: i64,
    category_id: i64,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
    total_idr: i64,
    platform_fee_idr: i64,
    expires_at: Option<DateTime<Utc>>,
}

async fn lock_contract(
    tx: &mut Transaction<'_, Postgres>,
    agency_id: i64,
    contract_no: &str,
) -> Result<LockedContract, ActionError> {
    sqlx::query_as!(
        LockedContract,
        "SELECT id, status, visitor_user_id, worker_id, category_id, start_date, end_date, total_idr, platform_fee_idr,
                expires_at
         FROM contracts WHERE agency_id = $1 AND contract_no = $2 FOR UPDATE",
        agency_id,
        contract_no
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ActionError::NotFound)
}

fn transition(current: &str, trigger: ContractTrigger) -> Result<ContractStatus, ActionError> {
    current
        .parse::<ContractStatus>()
        .and_then(|status| status.transition(trigger))
        .map_err(|_| ActionError::Rule("Kontrak ini sudah tidak menunggu persetujuan".into()))
}
