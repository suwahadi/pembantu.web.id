use askama::Template;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use db::admin::{
    self, AdminOrderRow, AttemptRow, CallbackRow, EscrowRow, LedgerEntryRow, PaymentRow,
    StatusCount,
};
use db::disputes::{self, DisputeSummary};
use db::orders::{self, OrderDetail, Scope};
use db::transfers::{self, TransferRow};
use domain::money::MoneyIdr;
use domain::status::{EscrowStatus, OrderStatus, PaymentStatus};
use serde::Deserialize;

use super::orders::{jakarta_text, timeline};
use crate::error::{AppResult, StatusPage};
use crate::extract::{AdminOnly, Member};
use crate::pager::{Pager, page_request};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Debug, Default, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    status: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    page: String,
}

#[derive(Template)]
#[template(path = "admin/orders.html")]
struct OrdersPage {
    ctx: PageContext,
    orders: Vec<AdminOrderRow>,
    pager: Pager,
    counts: Vec<StatusCount>,
    statuses: &'static [OrderStatus],
    current: String,
    search: String,
}

#[derive(Template)]
#[template(path = "admin/order_detail.html")]
struct OrderPage {
    ctx: PageContext,
    order: OrderDetail,
    timeline: Vec<(String, String)>,
    attempts: Vec<AttemptRow>,
    dispute: Option<DisputeSummary>,
    refunds: Vec<TransferRow>,
    payouts: Vec<TransferRow>,
    ledger: Vec<LedgerEntryRow>,
}

#[derive(Template)]
#[template(path = "admin/payments.html")]
struct PaymentsPage {
    ctx: PageContext,
    payments: Vec<PaymentRow>,
    pager: Pager,
    statuses: &'static [PaymentStatus],
    current: String,
}

#[derive(Template)]
#[template(path = "admin/payment_detail.html")]
struct PaymentPage {
    ctx: PageContext,
    order: OrderDetail,
    attempts: Vec<AttemptRow>,
    callbacks: Vec<CallbackRow>,
}

impl PaymentPage {
    fn time(&self, value: &chrono::DateTime<chrono::Utc>) -> String {
        jakarta_text(*value)
    }

    fn has_pending(&self) -> bool {
        self.attempts.iter().any(AttemptRow::is_pending)
    }
}

#[derive(Template)]
#[template(path = "admin/escrow.html")]
struct EscrowPage {
    ctx: PageContext,
    rows: Vec<EscrowRow>,
    pager: Pager,
    statuses: &'static [EscrowStatus],
    current: String,
    total: MoneyIdr,
}

pub async fn orders_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<ListQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<OrderStatus>().ok();
    let search = Some(query.q.trim()).filter(|value| !value.is_empty());
    let orders = admin::list_orders(&state.pool, status, search, page_request(&query.page)).await?;
    let pager = Pager::new(
        &orders,
        "/admin/orders",
        &[("status", &query.status), ("q", &query.q)],
    );
    let page = OrdersPage {
        ctx: member.page("Order").await?,
        orders: orders.items,
        pager,
        counts: admin::order_status_counts(&state.pool).await?,
        statuses: OrderStatus::ALL,
        current: status
            .map(|status| status.code().to_owned())
            .unwrap_or_default(),
        search: query.q.trim().to_owned(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn order_show(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find(&state.pool, Scope::Admin, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let page = OrderPage {
        ctx: member.page(&format!("Order {code}")).await?,
        timeline: timeline(&order),
        attempts: admin::payment_attempts(&state.pool, order.id).await?,
        dispute: disputes::latest_for_order(&state.pool, order.id).await?,
        refunds: transfers::refunds_for_order(&state.pool, order.id).await?,
        payouts: transfers::payouts_for_order(&state.pool, order.id).await?,
        ledger: admin::order_ledger(&state.pool, order.id).await?,
        order,
    };
    Ok(render(&page)?.into_response())
}

pub async fn payments_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<ListQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<PaymentStatus>().ok();
    let payments = admin::list_payments(&state.pool, status, page_request(&query.page)).await?;
    let pager = Pager::new(&payments, "/admin/payments", &[("status", &query.status)]);
    let page = PaymentsPage {
        ctx: member.page("Pembayaran").await?,
        payments: payments.items,
        pager,
        statuses: PaymentStatus::ALL,
        current: status
            .map(|status| status.code().to_owned())
            .unwrap_or_default(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn payment_show(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find(&state.pool, Scope::Admin, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let page = PaymentPage {
        ctx: member.page(&format!("Pembayaran {code}")).await?,
        attempts: admin::payment_attempts(&state.pool, order.id).await?,
        callbacks: admin::payment_callbacks(&state.pool, order.id).await?,
        order,
    };
    Ok(render(&page)?.into_response())
}

pub async fn payment_check(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find(&state.pool, Scope::Admin, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let pending: Vec<AttemptRow> = admin::payment_attempts(&state.pool, order.id)
        .await?
        .into_iter()
        .filter(AttemptRow::is_pending)
        .collect();
    let mut updated = 0;
    for attempt in &pending {
        match crate::jobs::reconcile_one(&state, &attempt.midtrans_order_id).await {
            Ok(true) => updated += 1,
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(%error, attempt = %attempt.midtrans_order_id, "cek status oleh admin gagal");
                session::flash(
                    member.session(),
                    FlashKind::Error,
                    "Status belum dapat dicek ke payment gateway.",
                )
                .await?;
                return Ok(
                    axum::response::Redirect::to(&format!("/admin/payments/{code}"))
                        .into_response(),
                );
            }
        }
    }
    let message = if updated > 0 {
        "Status pembayaran diperbarui dari payment gateway."
    } else {
        "Tidak ada perubahan status di payment gateway."
    };
    session::flash(member.session(), FlashKind::Success, message).await?;
    Ok(axum::response::Redirect::to(&format!("/admin/payments/{code}")).into_response())
}

pub async fn escrow_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<ListQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<EscrowStatus>().ok();
    let total = admin::escrow_total(&state.pool, status).await?;
    let rows = admin::list_escrow(&state.pool, status, page_request(&query.page)).await?;
    let pager = Pager::new(&rows, "/admin/escrow", &[("status", &query.status)]);
    let page = EscrowPage {
        ctx: member.page("Escrow").await?,
        rows: rows.items,
        pager,
        statuses: EscrowStatus::ALL,
        current: status
            .map(|status| status.code().to_owned())
            .unwrap_or_default(),
        total: MoneyIdr::new(total).unwrap_or_default(),
    };
    Ok(render(&page)?.into_response())
}
