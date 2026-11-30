use askama::Template;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use db::admin::LedgerEntryRow;
use db::reports::{self, AccountBalance, AuditFilter, AuditRow, LedgerFilter};
use serde::Deserialize;

use super::orders::jakarta_text;
use crate::error::AppResult;
use crate::extract::{AdminOnly, Member};
use crate::pager::{Pager, page_request};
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

pub async fn ledger(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<LedgerQuery>,
) -> AppResult<Response> {
    let filter = LedgerFilter {
        account: optional(&query.account),
        ref_type: optional(&query.ref_type),
        from: query.from.parse().ok(),
        to: query.to.parse().ok(),
    };
    let ledger = reports::ledger_entries(&state.pool, &filter, page_request(&query.page)).await?;
    let pager = Pager::new(
        &ledger,
        "/admin/wallet-ledger",
        &[
            ("account", &query.account),
            ("ref_type", &query.ref_type),
            ("from", &query.from),
            ("to", &query.to),
        ],
    );
    let page = LedgerPage {
        ctx: member.page("Wallet Ledger").await?,
        ledger: ledger.items,
        pager,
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
    let filter = AuditFilter {
        action: optional(&query.action),
        entity_type: optional(&query.entity),
        actor: optional(&query.actor),
    };
    let rows = reports::audit_logs(&state.pool, &filter, page_request(&query.page)).await?;
    let pager = Pager::new(
        &rows,
        "/admin/audit-logs",
        &[
            ("action", &query.action),
            ("entity", &query.entity),
            ("actor", &query.actor),
        ],
    );
    let page = AuditPage {
        ctx: member.page("Audit Log").await?,
        rows: rows.items,
        pager,
        query,
    };
    Ok(render(&page)?.into_response())
}
