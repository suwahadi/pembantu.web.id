use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use db::agencies;
use db::banks::{self, BankAccountRow, Owner};
use db::error::ActionError;
use domain::bank::{BANKS, Bank, BankAccountInput};
use domain::validation::FieldErrors;
use serde::Deserialize;

use crate::error::{AppResult, StatusPage};
use crate::extract::{AgencyOnly, Member, VisitorOnly};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render};

const PAGE_TITLE: &str = "Rekening Bank";
const ACCOUNT_ADDED: &str = "Rekening berhasil ditambahkan dan menunggu verifikasi admin.";
const PRIMARY_SET: &str = "Rekening utama berhasil diubah.";
const ACCOUNT_DELETED: &str = "Rekening berhasil dihapus.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shell {
    Public,
    Panel,
}

#[derive(Debug, Default, Deserialize)]
pub struct BankForm {
    #[serde(default)]
    bank_code: String,
    #[serde(default)]
    account_no: String,
    #[serde(default)]
    account_name: String,
}

#[derive(Template)]
#[template(path = "banks/public.html")]
struct PublicBanksPage {
    ctx: PageContext,
    accounts: Vec<BankAccountRow>,
    banks: [Bank; 14],
    form: BankForm,
    errors: FieldErrors,
    base: &'static str,
    purpose: &'static str,
}

#[derive(Template)]
#[template(path = "banks/panel.html")]
struct PanelBanksPage {
    ctx: PageContext,
    accounts: Vec<BankAccountRow>,
    banks: [Bank; 14],
    form: BankForm,
    errors: FieldErrors,
    base: &'static str,
    purpose: &'static str,
}

#[derive(Debug, Clone, Copy)]
struct Target {
    owner: Owner,
    shell: Shell,
    base: &'static str,
    purpose: &'static str,
}

const VISITOR_BASE: &str = "/rekening-bank";
const AGENCY_BASE: &str = "/agency/bank-accounts";
const VISITOR_PURPOSE: &str = "Rekening ini dipakai untuk menerima pengembalian dana (refund) jika ada sengketa yang diputuskan untuk Anda.";
const AGENCY_PURPOSE: &str =
    "Pembayaran untuk agency (payout) ditransfer ke rekening utama yang sudah terverifikasi.";

fn visitor_target(member: &Member<VisitorOnly>) -> Target {
    Target {
        owner: Owner::User(member.user.id),
        shell: Shell::Public,
        base: VISITOR_BASE,
        purpose: VISITOR_PURPOSE,
    }
}

async fn agency_target(state: &AppState, member: &Member<AgencyOnly>) -> AppResult<Option<Target>> {
    let agency = agencies::find_by_user(&state.pool, member.user.id).await?;
    Ok(agency.map(|agency| Target {
        owner: Owner::Agency(agency.id),
        shell: Shell::Panel,
        base: AGENCY_BASE,
        purpose: AGENCY_PURPOSE,
    }))
}

pub async fn visitor_index(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
) -> AppResult<Response> {
    let target = visitor_target(&member);
    show(
        &state,
        &member,
        target,
        BankForm::default(),
        FieldErrors::new(),
    )
    .await
}

pub async fn visitor_create(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Form(form): Form<BankForm>,
) -> AppResult<Response> {
    let target = visitor_target(&member);
    create(&state, &member, target, form).await
}

pub async fn visitor_primary(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let target = visitor_target(&member);
    let result = banks::set_primary(&state.pool, target.owner, member.user.id, id).await;
    finish(&member, target, result, PRIMARY_SET).await
}

pub async fn visitor_delete(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let target = visitor_target(&member);
    let result = banks::delete(&state.pool, target.owner, member.user.id, id).await;
    finish(&member, target, result, ACCOUNT_DELETED).await
}

pub async fn agency_index(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Response> {
    let Some(target) = agency_target(&state, &member).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    show(
        &state,
        &member,
        target,
        BankForm::default(),
        FieldErrors::new(),
    )
    .await
}

pub async fn agency_create(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Form(form): Form<BankForm>,
) -> AppResult<Response> {
    let Some(target) = agency_target(&state, &member).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    create(&state, &member, target, form).await
}

pub async fn agency_primary(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let Some(target) = agency_target(&state, &member).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let result = banks::set_primary(&state.pool, target.owner, member.user.id, id).await;
    finish(&member, target, result, PRIMARY_SET).await
}

pub async fn agency_delete(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let Some(target) = agency_target(&state, &member).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let result = banks::delete(&state.pool, target.owner, member.user.id, id).await;
    finish(&member, target, result, ACCOUNT_DELETED).await
}

async fn create<A>(
    state: &AppState,
    member: &Member<A>,
    target: Target,
    form: BankForm,
) -> AppResult<Response> {
    let input = BankAccountInput {
        bank_code: form.bank_code.clone(),
        account_no: form.account_no.clone(),
        account_name: form.account_name.clone(),
    };
    let draft = match input.validate() {
        Ok(draft) => draft,
        Err(errors) => return show(state, member, target, form, errors).await,
    };
    match banks::create(&state.pool, target.owner, member.user.id, &draft).await {
        Ok(_) => {
            session::flash(member.session(), FlashKind::Success, ACCOUNT_ADDED).await?;
            Ok(Redirect::to(target.base).into_response())
        }
        Err(ActionError::Rule(message)) => {
            let mut errors = FieldErrors::new();
            errors.add("form", message);
            show(state, member, target, form, errors).await
        }
        Err(ActionError::NotFound) => Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => Err(error.into()),
    }
}

async fn finish<A>(
    member: &Member<A>,
    target: Target,
    result: Result<(), ActionError>,
    success: &str,
) -> AppResult<Response> {
    match result {
        Ok(()) => session::flash(member.session(), FlashKind::Success, success).await?,
        Err(ActionError::Rule(message)) => {
            session::flash(member.session(), FlashKind::Error, message).await?
        }
        Err(ActionError::NotFound) => return Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => return Err(error.into()),
    }
    Ok(Redirect::to(target.base).into_response())
}

async fn show<A>(
    state: &AppState,
    member: &Member<A>,
    target: Target,
    form: BankForm,
    errors: FieldErrors,
) -> AppResult<Response> {
    let ctx = member.page(PAGE_TITLE).await?;
    let accounts = banks::list(&state.pool, target.owner).await?;
    let html = match target.shell {
        Shell::Public => render(&PublicBanksPage {
            ctx,
            accounts,
            banks: BANKS,
            form,
            errors,
            base: target.base,
            purpose: target.purpose,
        })?,
        Shell::Panel => render(&PanelBanksPage {
            ctx,
            accounts,
            banks: BANKS,
            form,
            errors,
            base: target.base,
            purpose: target.purpose,
        })?,
    };
    Ok(html.into_response())
}
