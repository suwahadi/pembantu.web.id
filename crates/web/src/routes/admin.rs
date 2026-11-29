use askama::Template;
use axum::Form;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use db::agencies::{self, AgencyReviewRow};
use db::banks::{self, BankReviewRow};
use db::catalog::{self, Visibility, WorkerProfile};
use db::error::ActionError;
use db::reviews::{self, ReviewRequest, WorkerReviewRow};
use domain::verification::{Decision, VerificationStatus};
use serde::Deserialize;

use crate::error::{AppResult, StatusPage};
use crate::extract::{AdminOnly, Member};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render, today_in_jakarta};

const ALL_FILTER: &str = "all";

#[derive(Debug, Default, Deserialize)]
pub struct StatusFilter {
    #[serde(default)]
    status: String,
}

impl StatusFilter {
    fn selected(&self) -> Option<VerificationStatus> {
        match self.status.as_str() {
            ALL_FILTER => None,
            "" => Some(VerificationStatus::Unverified),
            other => other.parse().ok(),
        }
    }

    fn code(&self) -> &'static str {
        self.selected().map_or(ALL_FILTER, VerificationStatus::code)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct ReviewForm {
    #[serde(default)]
    decision: String,
    #[serde(default)]
    reason: String,
}

impl ReviewForm {
    fn decision(&self) -> Option<Decision> {
        match self.decision.as_str() {
            "approve" => Some(Decision::Approve),
            "reject" => Some(Decision::Reject),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FilterTab {
    pub code: &'static str,
    pub label: &'static str,
}

const FILTER_TABS: [FilterTab; 4] = [
    FilterTab {
        code: "unverified",
        label: "Menunggu",
    },
    FilterTab {
        code: "verified",
        label: "Terverifikasi",
    },
    FilterTab {
        code: "rejected",
        label: "Ditolak",
    },
    FilterTab {
        code: ALL_FILTER,
        label: "Semua",
    },
];

#[derive(Template)]
#[template(path = "admin/agencies.html")]
struct AgenciesPage {
    ctx: PageContext,
    rows: Vec<AgencyReviewRow>,
    tabs: [FilterTab; 4],
    current: &'static str,
}

#[derive(Template)]
#[template(path = "admin/workers.html")]
struct WorkersPage {
    ctx: PageContext,
    rows: Vec<WorkerReviewRow>,
    tabs: [FilterTab; 4],
    current: &'static str,
}

#[derive(Template)]
#[template(path = "admin/worker_detail.html")]
struct WorkerDetailPage {
    ctx: PageContext,
    worker: WorkerProfile,
    age: Option<i32>,
}

#[derive(Template)]
#[template(path = "admin/bank_accounts.html")]
struct BankAccountsPage {
    ctx: PageContext,
    rows: Vec<BankReviewRow>,
    tabs: [FilterTab; 4],
    current: &'static str,
}

pub async fn agencies_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(filter): Query<StatusFilter>,
) -> AppResult<Response> {
    let page = AgenciesPage {
        ctx: member.page("Verifikasi Agency").await?,
        rows: agencies::list_for_review(&state.pool, filter.selected()).await?,
        tabs: FILTER_TABS,
        current: filter.code(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn review_agency(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<ReviewForm>,
) -> AppResult<Response> {
    let Some(request) = request(&form, &member) else {
        return Ok(StatusPage::bad_request().into_response());
    };
    let result = reviews::review_agency(&state.pool, id, request).await;
    finish(&member, result, "Agency", "/admin/agencies").await
}

pub async fn workers_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(filter): Query<StatusFilter>,
) -> AppResult<Response> {
    let page = WorkersPage {
        ctx: member.page("Verifikasi Tenaga Kerja").await?,
        rows: reviews::list_workers(&state.pool, filter.selected()).await?,
        tabs: FILTER_TABS,
        current: filter.code(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn worker_detail(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(public_id): Path<String>,
) -> AppResult<Response> {
    let Some(worker) =
        catalog::find_worker_profile(&state.pool, &public_id, Visibility::Any).await?
    else {
        return Ok(StatusPage::not_found().into_response());
    };
    let age = worker.age_on(today_in_jakarta());
    let page = WorkerDetailPage {
        ctx: member.page("Detail Tenaga Kerja").await?,
        worker,
        age,
    };
    Ok(render(&page)?.into_response())
}

pub async fn review_worker(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(public_id): Path<String>,
    Form(form): Form<ReviewForm>,
) -> AppResult<Response> {
    let Some(request) = request(&form, &member) else {
        return Ok(StatusPage::bad_request().into_response());
    };
    let result = reviews::review_worker(&state.pool, &public_id, request).await;
    finish(
        &member,
        result,
        "Tenaga kerja",
        &format!("/admin/workers/{public_id}"),
    )
    .await
}

pub async fn bank_accounts_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(filter): Query<StatusFilter>,
) -> AppResult<Response> {
    let page = BankAccountsPage {
        ctx: member.page("Verifikasi Rekening").await?,
        rows: banks::list_for_review(&state.pool, filter.selected()).await?,
        tabs: FILTER_TABS,
        current: filter.code(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn review_bank_account(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<ReviewForm>,
) -> AppResult<Response> {
    let Some(request) = request(&form, &member) else {
        return Ok(StatusPage::bad_request().into_response());
    };
    let result = reviews::review_bank_account(&state.pool, id, request).await;
    finish(&member, result, "Rekening", "/admin/bank-accounts").await
}

fn request<'a>(form: &'a ReviewForm, member: &Member<AdminOnly>) -> Option<ReviewRequest<'a>> {
    form.decision().map(|decision| ReviewRequest {
        decision,
        reason: &form.reason,
        admin_user_id: member.user.id,
    })
}

async fn finish(
    member: &Member<AdminOnly>,
    result: Result<VerificationStatus, ActionError>,
    subject: &str,
    back: &str,
) -> AppResult<Response> {
    match result {
        Ok(VerificationStatus::Verified) => {
            session::flash(
                member.session(),
                FlashKind::Success,
                format!("{subject} berhasil diverifikasi."),
            )
            .await?;
        }
        Ok(_) => {
            session::flash(
                member.session(),
                FlashKind::Success,
                format!("{subject} ditolak."),
            )
            .await?;
        }
        Err(ActionError::Rule(message)) => {
            session::flash(member.session(), FlashKind::Error, message).await?
        }
        Err(ActionError::NotFound) => return Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => return Err(error.into()),
    }
    Ok(Redirect::to(back).into_response())
}
