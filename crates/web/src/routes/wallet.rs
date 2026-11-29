use askama::Template;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use db::agencies;
use db::ledger::{self, StatementRow};
use domain::ledger::Account;

use super::orders::jakarta_text;
use crate::error::{AppResult, StatusPage};
use crate::extract::{AgencyOnly, Member, VisitorOnly};
use crate::state::AppState;
use crate::views::{PageContext, render};

const PAGE_TITLE: &str = "Wallet Ledger";
const VISITOR_INFO: &str = "Saldo ini adalah dana pengembalian yang menjadi hak Anda dan belum ditransfer. Saldo berkurang setelah admin mentransfer refund ke rekening Anda.";
const AGENCY_INFO: &str = "Saldo ini adalah dana yang menjadi hak agency dan belum ditransfer. Saldo berkurang setelah admin mentransfer payout ke rekening agency.";

#[derive(Debug, Clone)]
pub struct EntryView {
    pub time: String,
    pub description: String,
    pub change: String,
    pub is_credit: bool,
    pub balance: String,
}

impl EntryView {
    fn from_row(row: &StatementRow) -> Self {
        Self {
            time: jakarta_text(row.created_at),
            description: row
                .description
                .clone()
                .unwrap_or_else(|| row.ref_type.clone()),
            change: row.change.to_string(),
            is_credit: row.is_credit,
            balance: row.balance_text(),
        }
    }
}

#[derive(Template)]
#[template(path = "wallet/public.html")]
struct PublicPage {
    ctx: PageContext,
    balance: String,
    entries: Vec<EntryView>,
    info: &'static str,
}

#[derive(Template)]
#[template(path = "wallet/panel.html")]
struct PanelPage {
    ctx: PageContext,
    balance: String,
    entries: Vec<EntryView>,
    info: &'static str,
}

pub async fn visitor(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
) -> AppResult<Response> {
    let account = Account::CustomerRefundable(member.user.id).to_string();
    let (balance, entries) = load(&state, &account).await?;
    let page = PublicPage {
        ctx: member.page(PAGE_TITLE).await?,
        balance,
        entries,
        info: VISITOR_INFO,
    };
    Ok(render(&page)?.into_response())
}

pub async fn agency(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let account = Account::AgencyPayable(agency.id).to_string();
    let (balance, entries) = load(&state, &account).await?;
    let page = PanelPage {
        ctx: member.page(PAGE_TITLE).await?,
        balance,
        entries,
        info: AGENCY_INFO,
    };
    Ok(render(&page)?.into_response())
}

async fn load(state: &AppState, account: &str) -> AppResult<(String, Vec<EntryView>)> {
    let rows = ledger::statement(&state.pool, account).await?;
    let balance = rows
        .first()
        .map_or_else(|| "Rp 0".to_owned(), StatementRow::balance_text);
    Ok((balance, rows.iter().map(EntryView::from_row).collect()))
}
