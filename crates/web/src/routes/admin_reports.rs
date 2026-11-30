use askama::Template;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use db::admin::LedgerEntryRow;
use db::pagination::PageRequest;
use db::reports::{self, AccountBalance, AuditFilter, AuditRow, LedgerFilter};
use serde::Deserialize;
use serde_json::json;

use super::orders::jakarta_text;
use crate::csv_export::{self, Cell, Csv};
use crate::error::AppResult;
use crate::extract::{AdminOnly, Member};
use crate::pager::{Pager, page_request, page_url};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Debug, Default, Deserialize)]
pub struct LedgerQuery {
    #[serde(default)]
    account: String,
    #[serde(default)]
    ref_type: String,
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    page: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct AuditQuery {
    #[serde(default)]
    action: String,
    #[serde(default)]
    entity: String,
    #[serde(default)]
    actor: String,
    #[serde(default)]
    page: String,
}

impl LedgerQuery {
    pub fn is_ref_type(&self, value: &str) -> bool {
        self.ref_type == value
    }
}

impl AuditQuery {
    pub fn is_entity(&self, value: &str) -> bool {
        self.entity == value
    }
}

#[derive(Template)]
#[template(path = "admin/wallet_ledger.html")]
struct LedgerPage {
    ctx: PageContext,
    ledger: Vec<LedgerEntryRow>,
    pager: Pager,
    export_url: String,
    balances: Vec<AccountBalance>,
    query: LedgerQuery,
}

impl LedgerPage {
    fn time(&self, value: &chrono::DateTime<chrono::Utc>) -> String {
        jakarta_text(*value)
    }
}

#[derive(Template)]
#[template(path = "admin/audit_logs.html")]
struct AuditPage {
    ctx: PageContext,
    rows: Vec<AuditRow>,
    pager: Pager,
    export_url: String,
    query: AuditQuery,
}

impl AuditPage {
    fn time(&self, value: &chrono::DateTime<chrono::Utc>) -> String {
        jakarta_text(*value)
    }
}

fn optional(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

const LEDGER_PATH: &str = "/admin/wallet-ledger";
const LEDGER_EXPORT_PATH: &str = "/admin/wallet-ledger/export.csv";
const AUDIT_PATH: &str = "/admin/audit-logs";
const AUDIT_EXPORT_PATH: &str = "/admin/audit-logs/export.csv";

impl LedgerQuery {
    fn filter(&self) -> LedgerFilter {
        LedgerFilter {
            account: optional(&self.account),
            ref_type: optional(&self.ref_type),
            from: self.from.parse().ok(),
            to: self.to.parse().ok(),
        }
    }

    fn params(&self) -> [(&'static str, &str); 4] {
        [
            ("account", self.account.as_str()),
            ("ref_type", self.ref_type.as_str()),
            ("from", self.from.as_str()),
            ("to", self.to.as_str()),
        ]
    }
}

impl AuditQuery {
    fn filter(&self) -> AuditFilter {
        AuditFilter {
            action: optional(&self.action),
            entity_type: optional(&self.entity),
            actor: optional(&self.actor),
        }
    }

    fn params(&self) -> [(&'static str, &str); 3] {
        [
            ("action", self.action.as_str()),
            ("entity", self.entity.as_str()),
            ("actor", self.actor.as_str()),
        ]
    }
}

pub async fn ledger(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<LedgerQuery>,
) -> AppResult<Response> {
    let ledger =
        reports::ledger_entries(&state.pool, &query.filter(), page_request(&query.page)).await?;
    let pager = Pager::new(&ledger, LEDGER_PATH, &query.params());
    let export_url = page_url(LEDGER_EXPORT_PATH, &query.params(), 1);
    let page = LedgerPage {
        ctx: member.page("Wallet Ledger").await?,
        ledger: ledger.items,
        pager,
        export_url,
        balances: reports::account_balances(&state.pool).await?,
        query,
    };
    Ok(render(&page)?.into_response())
}

pub async fn audit(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<AuditQuery>,
) -> AppResult<Response> {
    let rows = reports::audit_logs(&state.pool, &query.filter(), page_request(&query.page)).await?;
    let pager = Pager::new(&rows, AUDIT_PATH, &query.params());
    let export_url = page_url(AUDIT_EXPORT_PATH, &query.params(), 1);
    let page = AuditPage {
        ctx: member.page("Audit Log").await?,
        rows: rows.items,
        pager,
        export_url,
        query,
    };
    Ok(render(&page)?.into_response())
}

pub async fn ledger_export(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<LedgerQuery>,
) -> AppResult<Response> {
    let ledger =
        reports::ledger_entries(&state.pool, &query.filter(), PageRequest::export()).await?;
    let mut csv = Csv::new(&[
        "Waktu",
        "Entry key",
        "Debit",
        "Kredit",
        "Nominal (Rp)",
        "Referensi",
        "ID referensi",
        "Keterangan",
    ]);
    for row in &ledger.items {
        csv.push(&[
            Cell::time(row.created_at),
            Cell::text(&row.entry_key),
            Cell::text(&row.debit_account),
            Cell::text(&row.credit_account),
            Cell::Number(row.amount_idr),
            Cell::text(&row.ref_type),
            Cell::Number(row.ref_id),
            Cell::optional(row.description.clone()),
        ]);
    }
    let filters = json!({ "account": query.account, "ref_type": query.ref_type, "from": query.from, "to": query.to });
    csv_export::download(&state, &member, "wallet-ledger", filters, csv).await
}

pub async fn audit_export(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<AuditQuery>,
) -> AppResult<Response> {
    let rows = reports::audit_logs(&state.pool, &query.filter(), PageRequest::export()).await?;
    let mut csv = Csv::new(&[
        "Waktu",
        "Aksi",
        "Entitas",
        "ID entitas",
        "Aktor",
        "Peran",
        "Data",
    ]);
    for row in &rows.items {
        csv.push(&[
            Cell::time(row.created_at),
            Cell::text(&row.action),
            Cell::text(&row.entity_type),
            Cell::Number(row.entity_id),
            Cell::optional(row.actor_name.clone()),
            Cell::optional(row.actor_role.clone()),
            Cell::text(row.detail()),
        ]);
    }
    let filters = json!({ "action": query.action, "entity": query.entity, "actor": query.actor });
    csv_export::download(&state, &member, "audit-log", filters, csv).await
}
