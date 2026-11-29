use askama::Template;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use db::agencies;
use db::disputes::{self, DisputeSummary};
use db::orders::{self, OrderDetail, OrderRow, Scope};
use db::transfers::{self, TransferRow};
use domain::status::OrderStatus;
use serde::Deserialize;

use super::flash_result;
use super::orders::timeline;
use crate::error::{AppResult, StatusPage};
use crate::extract::{AgencyOnly, Member};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Debug, Default, Deserialize)]
pub struct StatusQuery {
    #[serde(default)]
    status: String,
}

#[derive(Template)]
#[template(path = "agency/orders.html")]
struct OrdersPage {
    ctx: PageContext,
    orders: Vec<OrderRow>,
    statuses: &'static [OrderStatus],
    current: String,
}

#[derive(Template)]
#[template(path = "agency/order_detail.html")]
struct OrderPage {
    ctx: PageContext,
    order: OrderDetail,
    timeline: Vec<(String, String)>,
    dispute: Option<DisputeSummary>,
    payouts: Vec<TransferRow>,
}

pub async fn index(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Query(query): Query<StatusQuery>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let status = query.status.parse::<OrderStatus>().ok();
    let page = OrdersPage {
        ctx: member.page("Order").await?,
        orders: orders::list_for_agency(&state.pool, agency.id, status).await?,
        statuses: OrderStatus::ALL,
        current: status
            .map(|status| status.code().to_owned())
            .unwrap_or_default(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn show(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let Some(order) = orders::find(&state.pool, Scope::Agency(agency.id), &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let page = OrderPage {
        ctx: member.page(&format!("Order {code}")).await?,
        timeline: timeline(&order),
        dispute: disputes::latest_for_order(&state.pool, order.id).await?,
        payouts: transfers::payouts_for_order(&state.pool, order.id).await?,
        order,
    };
    Ok(render(&page)?.into_response())
}

pub async fn start(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let result = db::flow::start_work(&state.pool, agency.id, member.user.id, &code)
        .await
        .map(|()| "Pekerjaan ditandai sudah dimulai.".to_owned());
    flash_result(&member, result, &format!("/agency/orders/{code}")).await
}

pub async fn finish(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let result = db::flow::finish_work(&state.pool, agency.id, member.user.id, &code)
        .await
        .map(|()| "Pekerjaan ditandai selesai. Menunggu konfirmasi pengunjung.".to_owned());
    flash_result(&member, result, &format!("/agency/orders/{code}")).await
}
