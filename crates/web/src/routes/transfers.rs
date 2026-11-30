use askama::Template;
use axum::Form;
use axum::extract::{Multipart, Path, Query, State};
use axum::response::{IntoResponse, Response};
use db::transfers::{self, Kind, Proof, TransferRow};
use domain::dispute::validate_transfer;
use domain::status::{PayoutStatus, RefundStatus};
use serde::Deserialize;

use super::flash_result;
use crate::csv_export::{self, Cell, Csv};
use crate::error::{AppError, AppResult, StatusPage};
use crate::extract::{AdminOnly, Member};
use crate::multipart::MultipartForm;
use crate::pager::page_url;
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::storage::PROOF_DIR;
use crate::uploads;
use crate::views::{PageContext, render};

const REFUNDS_PATH: &str = "/admin/refunds";
const PAYOUTS_PATH: &str = "/admin/payouts";
const REFUNDS_EXPORT_PATH: &str = "/admin/refunds/export.csv";
const PAYOUTS_EXPORT_PATH: &str = "/admin/payouts/export.csv";
const REASON_MIN: usize = 5;

#[derive(Debug, Default, Deserialize)]
pub struct StatusQuery {
    #[serde(default)]
    status: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct ReasonForm {
    #[serde(default)]
    reason: String,
}

#[derive(Debug, Clone, Copy)]
pub struct StatusTab {
    pub code: &'static str,
    pub label: &'static str,
}

#[derive(Template)]
#[template(path = "admin/transfers.html")]
struct TransfersPage {
    ctx: PageContext,
    rows: Vec<TransferRow>,
    tabs: Vec<StatusTab>,
    current: String,
    base: &'static str,
    is_refund: bool,
    export_url: String,
}

impl TransfersPage {
    fn status_label(&self, code: &str) -> &'static str {
        if self.is_refund {
            transfers::refund_status_label(code)
        } else {
            transfers::payout_status_label(code)
        }
    }
}

pub async fn refunds(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<StatusQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<RefundStatus>().ok();
    let page = TransfersPage {
        ctx: member.page("Antrean Refund").await?,
        rows: transfers::list_refunds(&state.pool, status).await?,
        tabs: RefundStatus::ALL
            .iter()
            .map(|status| StatusTab {
                code: status.code(),
                label: status.label(),
            })
            .collect(),
        current: status
            .map(|status| status.code().to_owned())
            .unwrap_or_default(),
        base: REFUNDS_PATH,
        is_refund: true,
        export_url: page_url(REFUNDS_EXPORT_PATH, &[("status", query.status.as_str())], 1),
    };
    Ok(render(&page)?.into_response())
}

pub async fn payouts(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<StatusQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<PayoutStatus>().ok();
    let page = TransfersPage {
        ctx: member.page("Antrean Payout").await?,
        rows: transfers::list_payouts(&state.pool, status).await?,
        tabs: PayoutStatus::ALL
            .iter()
            .map(|status| StatusTab {
                code: status.code(),
                label: status.label(),
            })
            .collect(),
        current: status
            .map(|status| status.code().to_owned())
            .unwrap_or_default(),
        base: PAYOUTS_PATH,
        is_refund: false,
        export_url: page_url(PAYOUTS_EXPORT_PATH, &[("status", query.status.as_str())], 1),
    };
    Ok(render(&page)?.into_response())
}

pub async fn refunds_export(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<StatusQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<RefundStatus>().ok();
    let rows = transfers::list_refunds(&state.pool, status).await?;
    let csv = transfer_csv(&rows, "Pengunjung", transfers::refund_status_label);
    let filters = serde_json::json!({ "status": query.status });
    csv_export::download(&state, &member, "refunds", filters, csv).await
}

pub async fn payouts_export(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<StatusQuery>,
) -> AppResult<Response> {
    let status = query.status.parse::<PayoutStatus>().ok();
    let rows = transfers::list_payouts(&state.pool, status).await?;
    let csv = transfer_csv(&rows, "Agency", transfers::payout_status_label);
    let filters = serde_json::json!({ "status": query.status });
    csv_export::download(&state, &member, "payouts", filters, csv).await
}

fn transfer_csv(rows: &[TransferRow], payee: &str, label: fn(&str) -> &'static str) -> Csv {
    let mut csv = Csv::new(&[
        "Kode order",
        payee,
        "Status",
        "Nominal (Rp)",
        "Bank",
        "Nomor rekening",
        "Atas nama",
        "Referensi transfer",
        "Catatan",
        "Dibayar",
        "Dibuat",
    ]);
    for row in rows {
        csv.push(&[
            Cell::text(&row.order_code),
            Cell::text(&row.payee_name),
            Cell::text(label(&row.status)),
            Cell::Number(row.amount_idr),
            Cell::optional(row.bank_name.clone()),
            Cell::optional(row.account_no.clone()),
            Cell::optional(row.account_name.clone()),
            Cell::optional(row.transfer_ref.clone()),
            Cell::optional(row.note.clone()),
            Cell::optional_time(row.paid_at),
            Cell::time(row.created_at),
        ]);
    }
    csv
}

pub async fn process_refund(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    process(&state, &member, Kind::Refund, id).await
}

pub async fn process_payout(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    process(&state, &member, Kind::Payout, id).await
}

pub async fn pay_refund(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    multipart: Multipart,
) -> AppResult<Response> {
    pay(&state, &member, Kind::Refund, id, multipart).await
}

pub async fn pay_payout(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    multipart: Multipart,
) -> AppResult<Response> {
    pay(&state, &member, Kind::Payout, id, multipart).await
}

pub async fn cancel_refund(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<ReasonForm>,
) -> AppResult<Response> {
    let Some(reason) = valid_reason(&member, &form.reason).await? else {
        return Ok(axum::response::Redirect::to(REFUNDS_PATH).into_response());
    };
    let result = transfers::cancel_refund(&state.pool, id, member.user.id, &reason)
        .await
        .map(|()| "Refund dibatalkan. Dispute kembali ditinjau.".to_owned());
    flash_result(&member, result, REFUNDS_PATH).await
}

pub async fn fail_payout(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<ReasonForm>,
) -> AppResult<Response> {
    let Some(reason) = valid_reason(&member, &form.reason).await? else {
        return Ok(axum::response::Redirect::to(PAYOUTS_PATH).into_response());
    };
    let result = transfers::mark_payout_failed(&state.pool, id, member.user.id, &reason)
        .await
        .map(|()| "Payout ditandai gagal.".to_owned());
    flash_result(&member, result, PAYOUTS_PATH).await
}

pub async fn retry_payout(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let result = transfers::retry_payout(&state.pool, id, member.user.id)
        .await
        .map(|()| "Payout dimasukkan kembali ke antrean.".to_owned());
    flash_result(&member, result, PAYOUTS_PATH).await
}

async fn process(
    state: &AppState,
    member: &Member<AdminOnly>,
    kind: Kind,
    id: i64,
) -> AppResult<Response> {
    let result = transfers::start_processing(&state.pool, kind, id, member.user.id)
        .await
        .map(|()| "Transfer ditandai sedang diproses.".to_owned());
    flash_result(member, result, back(kind)).await
}

async fn pay(
    state: &AppState,
    member: &Member<AdminOnly>,
    kind: Kind,
    id: i64,
    multipart: Multipart,
) -> AppResult<Response> {
    let Ok(upload) = MultipartForm::read(multipart).await else {
        return Ok(StatusPage::bad_request().into_response());
    };
    let proof = upload.file("proof");
    let (transfer_ref, note) = match validate_transfer(
        &upload.text("transfer_ref"),
        &upload.text("note"),
        proof.is_some(),
    ) {
        Ok(values) => values,
        Err(errors) => {
            let message = ["transfer_ref", "proof", "note"]
                .iter()
                .find_map(|field| errors.get(field))
                .unwrap_or_default()
                .to_owned();
            session::flash(member.session(), FlashKind::Error, message).await?;
            return Ok(axum::response::Redirect::to(back(kind)).into_response());
        }
    };
    let Some(bytes) = proof else {
        return Ok(StatusPage::bad_request().into_response());
    };
    let document = match uploads::document(bytes).await {
        Ok(document) => document,
        Err(error) => {
            session::flash(member.session(), FlashKind::Error, error.to_string()).await?;
            return Ok(axum::response::Redirect::to(back(kind)).into_response());
        }
    };
    let path = state
        .storage
        .save_upload(PROOF_DIR, &document)
        .await
        .map_err(AppError::Storage)?;
    let proof = Proof {
        file_path: &path,
        transfer_ref: &transfer_ref,
        note: note.as_deref(),
    };
    let result = transfers::mark_paid(&state.pool, kind, id, member.user.id, proof).await;
    if result.is_err() {
        state.storage.delete(&path).await;
    }
    flash_result(
        member,
        result.map(|()| "Transfer tercatat sudah dibayar.".to_owned()),
        back(kind),
    )
    .await
}

async fn valid_reason(member: &Member<AdminOnly>, reason: &str) -> AppResult<Option<String>> {
    let reason = reason.trim();
    if reason.chars().count() < REASON_MIN {
        session::flash(
            member.session(),
            FlashKind::Error,
            "Alasan minimal 5 karakter.",
        )
        .await?;
        return Ok(None);
    }
    Ok(Some(reason.to_owned()))
}

fn back(kind: Kind) -> &'static str {
    match kind {
        Kind::Refund => REFUNDS_PATH,
        Kind::Payout => PAYOUTS_PATH,
    }
}
