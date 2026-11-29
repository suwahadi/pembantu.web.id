use askama::Template;
use axum::extract::State;
use axum::response::Html;
use db::admin::{self, StatusCount};
use db::agencies::{self, AgencySummary};
use db::reports::{self, Metrics, Mismatch};
use db::stats::{self, AdminOverview};

use crate::error::AppResult;
use crate::extract::{AdminOnly, AgencyOnly, Member};
use crate::state::AppState;
use crate::views::{PageContext, render};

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
    metrics: Metrics,
    counts: Vec<StatusCount>,
    mismatches: Vec<Mismatch>,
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
        metrics: reports::metrics(&state.pool).await?,
        counts: admin::order_status_counts(&state.pool).await?,
        mismatches: reports::reconcile(&state.pool).await?,
    })
}
