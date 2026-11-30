use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use db::agencies;
use db::contracts::{self, ContractRow};
use db::error::ActionError;
use domain::checkout::validate_rejection_reason;
use domain::status::ContractStatus;
use serde::Deserialize;

use crate::error::{AppResult, StatusPage};
use crate::extract::{AgencyOnly, Member};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render, today_in_jakarta};

const QUEUE_PATH: &str = "/agency/contracts";

#[derive(Debug, Default, Deserialize)]
pub struct RejectForm {
    #[serde(default)]
    reason: String,
}

#[derive(Template)]
#[template(path = "agency/contracts.html")]
struct ContractsPage {
    ctx: PageContext,
    contracts: Vec<ContractRow>,
}

pub async fn index(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let page = ContractsPage {
        ctx: member.page("Kontrak Masuk").await?,
        contracts: contracts::list_for_agency(
            &state.pool,
            agency.id,
            ContractStatus::SignedByVisitor,
        )
        .await?,
    };
    Ok(render(&page)?.into_response())
}

pub async fn sign(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(contract_no): Path<String>,
) -> AppResult<Response> {
    if let Some(blocked) =
        super::account::guard_verified(&state, &member, "/agency/contracts").await?
    {
        return Ok(blocked);
    }
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let result = contracts::agency_sign(
        &state.pool,
        agency.id,
        member.user.id,
        &contract_no,
        today_in_jakarta(),
    )
    .await
    .map(|order_code| {
        format!("Kontrak disetujui. Order {order_code} menunggu pembayaran pengunjung.")
    });
    finish(&member, result).await
}

pub async fn reject(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(contract_no): Path<String>,
    Form(form): Form<RejectForm>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let reason = match validate_rejection_reason(&form.reason) {
        Ok(reason) => reason,
        Err(errors) => {
            let message = errors.get("reason").unwrap_or_default().to_owned();
            session::flash(member.session(), FlashKind::Error, message).await?;
            return Ok(Redirect::to(QUEUE_PATH).into_response());
        }
    };
    let result = contracts::agency_reject(
        &state.pool,
        agency.id,
        member.user.id,
        &contract_no,
        &reason,
    )
    .await
    .map(|()| "Kontrak ditolak dan pengunjung telah diberi tahu.".to_owned());
    finish(&member, result).await
}

async fn finish(
    member: &Member<AgencyOnly>,
    result: Result<String, ActionError>,
) -> AppResult<Response> {
    match result {
        Ok(message) => session::flash(member.session(), FlashKind::Success, message).await?,
        Err(ActionError::Rule(message)) => {
            session::flash(member.session(), FlashKind::Error, message).await?
        }
        Err(ActionError::NotFound) => return Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => return Err(error.into()),
    }
    Ok(Redirect::to(QUEUE_PATH).into_response())
}
