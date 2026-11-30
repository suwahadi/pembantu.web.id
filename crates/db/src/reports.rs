use chrono::{DateTime, NaiveDate, Utc};
use domain::money::MoneyIdr;
use serde_json::Value;
use sqlx::PgPool;

use crate::admin::LedgerEntryRow;
use crate::error::DbError;
use crate::pagination::{PageRequest, Paged};

#[derive(Debug, Clone, Default)]
pub struct LedgerFilter {
    pub account: Option<String>,
    pub ref_type: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

pub async fn ledger_entries(
    pool: &PgPool,
    filter: &LedgerFilter,
    request: PageRequest,
) -> Result<Paged<LedgerEntryRow>, DbError> {
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!" FROM wallet_ledgers
           WHERE ($1::text IS NULL OR debit_account = $1 OR credit_account = $1)
             AND ($2::text IS NULL OR ref_type = $2)
             AND ($3::date IS NULL OR created_at >= $3::date)
             AND ($4::date IS NULL OR created_at < $4::date + 1)"#,
        filter.account,
        filter.ref_type,
        filter.from,
        filter.to
    )
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as!(
        LedgerEntryRow,
        "SELECT entry_key, debit_account, credit_account, amount_idr, ref_type, ref_id, description, created_at
         FROM wallet_ledgers
         WHERE ($1::text IS NULL OR debit_account = $1 OR credit_account = $1)
           AND ($2::text IS NULL OR ref_type = $2)
           AND ($3::date IS NULL OR created_at >= $3::date)
           AND ($4::date IS NULL OR created_at < $4::date + 1)
         ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6",
        filter.account,
        filter.ref_type,
        filter.from,
        filter.to,
        request.limit(),
        request.offset()
    )
    .fetch_all(pool)
    .await?;
    Ok(Paged::new(rows, total, request))
}

#[derive(Debug, Clone)]
pub struct AccountBalance {
    pub account: String,
    pub balance: i64,
}

impl AccountBalance {
    pub fn balance_text(&self) -> String {
        signed_money(self.balance)
    }
}

pub fn signed_money(amount: i64) -> String {
    MoneyIdr::new(amount)
        .map(|money| money.to_string())
        .unwrap_or_else(|_| {
            format!(
                "-{}",
                MoneyIdr::new(amount.saturating_abs()).unwrap_or_default()
            )
        })
}

pub async fn account_balances(pool: &PgPool) -> Result<Vec<AccountBalance>, DbError> {
    let rows = sqlx::query_as!(
        AccountBalance,
        r#"SELECT account AS "account!", SUM(delta)::bigint AS "balance!" FROM (
               SELECT credit_account AS account, amount_idr AS delta FROM wallet_ledgers
               UNION ALL
               SELECT debit_account, -amount_idr FROM wallet_ledgers
           ) movements
           GROUP BY account ORDER BY account"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct AuditRow {
    pub created_at: DateTime<Utc>,
    pub action: String,
    pub entity_type: String,
    pub entity_id: i64,
    pub actor_name: Option<String>,
    pub actor_role: Option<String>,
    pub after_data: Option<Value>,
}

impl AuditRow {
    pub fn detail(&self) -> String {
        self.after_data
            .as_ref()
            .map(Value::to_string)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct AuditFilter {
    pub action: Option<String>,
    pub entity_type: Option<String>,
    pub actor: Option<String>,
}

pub async fn audit_logs(
    pool: &PgPool,
    filter: &AuditFilter,
    request: PageRequest,
) -> Result<Paged<AuditRow>, DbError> {
    let action = filter.action.as_deref().map(|value| format!("%{value}%"));
    let actor = filter.actor.as_deref().map(|value| format!("%{value}%"));
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!"
           FROM audit_logs a LEFT JOIN users u ON u.id = a.actor_user_id
           WHERE ($1::text IS NULL OR a.action ILIKE $1)
             AND ($2::text IS NULL OR a.entity_type = $2)
             AND ($3::text IS NULL OR u.name ILIKE $3 OR u.email::text ILIKE $3)"#,
        action,
        filter.entity_type,
        actor
    )
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as!(
        AuditRow,
        r#"SELECT a.created_at, a.action, a.entity_type, a.entity_id, u.name AS "actor_name?", a.actor_role, a.after_data
           FROM audit_logs a LEFT JOIN users u ON u.id = a.actor_user_id
           WHERE ($1::text IS NULL OR a.action ILIKE $1)
             AND ($2::text IS NULL OR a.entity_type = $2)
             AND ($3::text IS NULL OR u.name ILIKE $3 OR u.email::text ILIKE $3)
           ORDER BY a.created_at DESC, a.id DESC LIMIT $4 OFFSET $5"#,
        action,
        filter.entity_type,
        actor,
        request.limit(),
        request.offset()
    )
    .fetch_all(pool)
    .await?;
    Ok(Paged::new(rows, total, request))
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Metrics {
    pub gmv: i64,
    pub platform_revenue: i64,
    pub escrow_held: i64,
    pub open_disputes: i64,
    pub pending_refunds: i64,
    pub pending_refund_amount: i64,
    pub pending_payouts: i64,
    pub pending_payout_amount: i64,
    pub orders_total: i64,
    pub orders_active: i64,
}

impl Metrics {
    pub fn money(amount: &i64) -> String {
        signed_money(*amount)
    }
}

pub async fn metrics(pool: &PgPool) -> Result<Metrics, DbError> {
    let row = sqlx::query_as!(
        Metrics,
        r#"SELECT
             (SELECT COALESCE(SUM(total_idr), 0)::bigint FROM orders WHERE status NOT IN ('pending_payment', 'cancelled')) AS "gmv!",
             (SELECT (COALESCE(SUM(CASE WHEN credit_account = 'platform:revenue' THEN amount_idr END), 0)
                    - COALESCE(SUM(CASE WHEN debit_account = 'platform:revenue' THEN amount_idr END), 0))::bigint
              FROM wallet_ledgers) AS "platform_revenue!",
             (SELECT COALESCE(SUM(amount_idr), 0)::bigint FROM escrow_holds WHERE status = 'hold') AS "escrow_held!",
             (SELECT count(*) FROM disputes WHERE status IN ('open', 'investigating')) AS "open_disputes!",
             (SELECT count(*) FROM refunds WHERE status IN ('queued', 'processing')) AS "pending_refunds!",
             (SELECT COALESCE(SUM(amount_idr), 0)::bigint FROM refunds WHERE status IN ('queued', 'processing')) AS "pending_refund_amount!",
             (SELECT count(*) FROM payouts WHERE status IN ('queued', 'processing', 'failed')) AS "pending_payouts!",
             (SELECT COALESCE(SUM(amount_idr), 0)::bigint FROM payouts WHERE status IN ('queued', 'processing', 'failed')) AS "pending_payout_amount!",
             (SELECT count(*) FROM orders) AS "orders_total!",
             (SELECT count(*) FROM orders WHERE status IN ('paid_escrow', 'in_progress', 'completed_by_agency', 'completed', 'disputed')) AS "orders_active!""#
    )
    .fetch_one(pool)
    .await?;
    Ok(row)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    pub check: String,
    pub expected: i64,
    pub actual: i64,
}

impl Mismatch {
    pub fn expected_text(&self) -> String {
        signed_money(self.expected)
    }

    pub fn actual_text(&self) -> String {
        signed_money(self.actual)
    }
}

pub async fn reconcile(pool: &PgPool) -> Result<Vec<Mismatch>, DbError> {
    let mut mismatches = Vec::new();
    let balances = account_balances(pool).await?;
    let total: i64 = balances.iter().map(|balance| balance.balance).sum();
    if total != 0 {
        mismatches.push(Mismatch {
            check: "Jumlah saldo semua akun".to_owned(),
            expected: 0,
            actual: total,
        });
    }
    let escrow = balances
        .iter()
        .find(|balance| balance.account == "escrow:hold")
        .map_or(0, |balance| balance.balance);
    let held = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount_idr), 0)::bigint AS "held!" FROM escrow_holds WHERE status = 'hold'"#
    )
    .fetch_one(pool)
    .await?;
    if escrow != held {
        mismatches.push(Mismatch {
            check: "Saldo escrow:hold dibanding escrow yang ditahan".to_owned(),
            expected: held,
            actual: escrow,
        });
    }
    let parties = sqlx::query!(
        r#"WITH balances AS (
               SELECT account, SUM(delta)::bigint AS balance FROM (
                   SELECT credit_account AS account, amount_idr AS delta FROM wallet_ledgers
                   UNION ALL SELECT debit_account, -amount_idr FROM wallet_ledgers) m
               GROUP BY account),
           expected AS (
               SELECT 'agency:' || agency_id || ':payable' AS account, SUM(amount_idr)::bigint AS amount
               FROM payouts WHERE status IN ('queued', 'processing', 'failed') GROUP BY agency_id
               UNION ALL
               SELECT 'customer:' || payee_user_id || ':refundable', SUM(amount_idr)::bigint
               FROM refunds WHERE status IN ('queued', 'processing') GROUP BY payee_user_id)
           SELECT COALESCE(b.account, e.account) AS "account!", COALESCE(e.amount, 0)::bigint AS "expected!",
                  COALESCE(b.balance, 0)::bigint AS "actual!"
           FROM balances b FULL OUTER JOIN expected e ON e.account = b.account
           WHERE (COALESCE(b.account, e.account) LIKE 'agency:%' OR COALESCE(b.account, e.account) LIKE 'customer:%')
             AND COALESCE(e.amount, 0) <> COALESCE(b.balance, 0)"#
    )
    .fetch_all(pool)
    .await?;
    mismatches.extend(parties.into_iter().map(|row| Mismatch {
        check: format!(
            "Saldo {} dibanding transfer yang belum dibayar",
            row.account
        ),
        expected: row.expected,
        actual: row.actual,
    }));
    Ok(mismatches)
}
