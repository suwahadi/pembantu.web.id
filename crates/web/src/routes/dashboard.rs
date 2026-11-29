use askama::Template;
use axum::extract::State;
use axum::response::Html;
use db::agencies::{self, AgencySummary};
use db::stats::{self, AdminOverview};

use crate::error::AppResult;
use crate::extract::{AdminOnly, AgencyOnly, Member, VisitorOnly};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Template)]
#[template(path = "visitor/orders.html")]
struct VisitorOrdersPage {
    ctx: PageContext,
}

#[derive(Template)]
#[template(path = "agency/dashboard.html")]
struct AgencyDashboardPage {
    ctx: PageContext,
    agency: Option<AgencySummary>,
}

#[derive(Template)]
#[template(path = "admin/dashboard.html")]
struct AdminDashboardPage {
    ctx: PageContext,
    overview: AdminOverview,
}

pub async fn visitor_orders(member: Member<VisitorOnly>) -> AppResult<Html<String>> {
    render(&VisitorOrdersPage {
        ctx: member.page("Pesanan Saya").await?,
    })
}

pub async fn agency(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Html<String>> {
    let agency = agencies::find_summary_by_user(&state.pool, member.user.id).await?;
    render(&AgencyDashboardPage {
        ctx: member.page("Dashboard Agency").await?,
        agency,
    })
}

pub async fn admin(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
) -> AppResult<Html<String>> {
    let overview = stats::admin_overview(&state.pool).await?;
    render(&AdminDashboardPage {
        ctx: member.page("Dashboard Admin").await?,
        overview,
    })
}
