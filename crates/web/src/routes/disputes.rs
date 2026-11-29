use askama::Template;
use axum::Form;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use db::disputes::{self, DisputeDetail, DisputeRow};
use domain::dispute::validate_decision;
use domain::status::DisputeStatus;
use domain::validation::FieldErrors;
use serde::Deserialize;

use super::flash_result;
use crate::error::{AppResult, StatusPage};
use crate::extract::{AdminOnly, Member};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Debug, Default, Deserialize)]
pub struct StatusQuery {
    #[serde(default)]
    status: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct DecisionForm {
    #[serde(default)]
    decision: String,
    #[serde(default)]
    refund_amount: String,
    #[serde(default)]
    note: String,
}

#[derive(Template)]
#[template(path = "admin/disputes.html")]
struct DisputesPage {
    ctx: PageContext,
    rows: Vec<DisputeRow>,
    statuses: &'static [DisputeStatus],
    current: String,
}

#[derive(Template)]
#[template(path = "admin/dispute_detail.html")]
struct DisputePage {
    ctx: PageContext,
    dispute: DisputeDetail,
    form: DecisionForm,
    errors: FieldErrors,
}

pub async fn index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<StatusQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<DisputeStatus>().ok();
    let page = DisputesPage {
        ctx: member.page("Dispute").await?,
        rows: disputes::list(&state.pool, status).await?,
        statuses: DisputeStatus::ALL,
        current: status
            .map(|status| status.code().to_owned())
            .unwrap_or_default(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn show(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let Some(dispute) = disputes::find(&state.pool, id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    render_detail(
        &member,
        dispute,
        DecisionForm::default(),
        FieldErrors::new(),
    )
    .await
}

pub async fn investigate(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let result = disputes::start_investigation(&state.pool, id, member.user.id)
        .await
        .map(|()| "Dispute ditandai sedang ditinjau.".to_owned());
    flash_result(&member, result, &format!("/admin/disputes/{id}")).await
}

pub async fn decide(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<DecisionForm>,
) -> AppResult<Response> {
    let Some(dispute) = disputes::find(&state.pool, id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let draft = match validate_decision(
        &form.decision,
        &form.refund_amount,
        &form.note,
        dispute.total(),
    ) {
        Ok(draft) => draft,
        Err(errors) => return render_detail(&member, dispute, form, errors).await,
    };
    let result = disputes::decide(
        &state.pool,
        id,
        member.user.id,
        &draft,
        state.config.business.platform_fee_bps,
    )
    .await
    .map(|()| "Keputusan dispute tersimpan.".to_owned());
    flash_result(&member, result, &format!("/admin/disputes/{id}")).await
}

async fn render_detail(
    member: &Member<AdminOnly>,
    dispute: DisputeDetail,
    form: DecisionForm,
    errors: FieldErrors,
) -> AppResult<Response> {
    let page = DisputePage {
        ctx: member.page(&format!("Dispute #{}", dispute.id)).await?,
        dispute,
        form,
        errors,
    };
    Ok(render(&page)?.into_response())
}
