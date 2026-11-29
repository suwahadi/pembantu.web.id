use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::http::HeaderName;
use axum::response::{Html, IntoResponse, Redirect, Response};
use chrono::{DateTime, Duration, FixedOffset, Utc};
use db::contracts::{self, ContractRow};
use db::error::ActionError;
use db::orders::{self, ActivePayment, OrderDetail, OrderRow};
use db::payments::{self, ChargeRecord};
use domain::datetime::format_datetime;
use domain::status::PaymentStatus;
use midtrans::{ChargeRequest, Customer, PaymentInstruction, PaymentMethod};
use serde::Deserialize;
use serde_json::Value;

use crate::error::{AppResult, StatusPage};
use crate::extract::{Member, VisitorOnly};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render};

const JAKARTA_OFFSET_SECONDS: i32 = 7 * 3600;
const HX_REDIRECT: HeaderName = HeaderName::from_static("hx-redirect");
const PAYMENT_UNAVAILABLE: &str = "Pembayaran online belum tersedia. Silakan hubungi admin.";
const CHARGE_FAILED: &str =
    "Gagal membuat tagihan pembayaran. Silakan coba lagi atau pilih metode lain.";
const CANCEL_PREVIOUS_FAILED: &str =
    "Tagihan sebelumnya belum dapat dibatalkan. Silakan coba beberapa saat lagi.";

#[derive(Debug, Clone)]
pub struct PaymentView {
    pub status: PaymentStatus,
    pub method_label: String,
    pub instruction: Option<PaymentInstruction>,
    pub expires_text: Option<String>,
}

impl PaymentView {
    fn from_active(payment: &ActivePayment) -> Option<Self> {
        let status = payment.status.parse::<PaymentStatus>().ok()?;
        let instruction = payment
            .instruction
            .as_ref()
            .and_then(|value| value.get("instruction"))
            .and_then(parse_instruction);
        Some(Self {
            status,
            method_label: method_label(instruction.as_ref()),
            instruction,
            expires_text: payment.expires_at.map(jakarta_text),
        })
    }

    pub fn is_pending(&self) -> bool {
        self.status == PaymentStatus::Pending
    }

    pub fn status_label(&self) -> &'static str {
        self.status.label()
    }

    pub fn va(&self) -> Option<(String, String)> {
        match &self.instruction {
            Some(PaymentInstruction::VirtualAccount { bank, number }) => {
                Some((bank.to_uppercase(), number.clone()))
            }
            _ => None,
        }
    }

    pub fn bill(&self) -> Option<(String, String)> {
        match &self.instruction {
            Some(PaymentInstruction::BillPayment {
                biller_code,
                bill_key,
            }) => Some((biller_code.clone(), bill_key.clone())),
            _ => None,
        }
    }

    pub fn qris(&self) -> Option<(Option<String>, Option<String>)> {
        match &self.instruction {
            Some(PaymentInstruction::Qris {
                qr_url,
                deeplink_url,
            }) => Some((qr_url.clone(), deeplink_url.clone())),
            _ => None,
        }
    }
}

fn parse_instruction(value: &Value) -> Option<PaymentInstruction> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    match value.get("kind").and_then(Value::as_str)? {
        "virtual_account" => Some(PaymentInstruction::VirtualAccount {
            bank: text("bank")?,
            number: text("number")?,
        }),
        "bill_payment" => Some(PaymentInstruction::BillPayment {
            biller_code: text("biller_code")?,
            bill_key: text("bill_key")?,
        }),
        "qris" => Some(PaymentInstruction::Qris {
            qr_url: text("qr_url"),
            deeplink_url: text("deeplink_url"),
        }),
        _ => None,
    }
}

fn method_label(instruction: Option<&PaymentInstruction>) -> String {
    match instruction {
        Some(PaymentInstruction::VirtualAccount { bank, .. }) => {
            format!("{} Virtual Account", bank.to_uppercase())
        }
        Some(PaymentInstruction::BillPayment { .. }) => PaymentMethod::Mandiri.label().to_owned(),
        Some(PaymentInstruction::Qris { .. }) => PaymentMethod::Gopay.label().to_owned(),
        None => "-".to_owned(),
    }
}

fn jakarta_text(value: DateTime<Utc>) -> String {
    let local = match FixedOffset::east_opt(JAKARTA_OFFSET_SECONDS) {
        Some(offset) => value.with_timezone(&offset).naive_local(),
        None => value.naive_utc(),
    };
    format!("{} WIB", format_datetime(local))
}

#[derive(Template)]
#[template(path = "visitor/orders.html")]
struct OrdersPage {
    ctx: PageContext,
    contracts: Vec<ContractRow>,
    orders: Vec<OrderRow>,
}

#[derive(Template)]
#[template(path = "visitor/order_detail.html")]
struct OrderPage {
    ctx: PageContext,
    order: OrderDetail,
    payment: Option<PaymentView>,
    timeline: Vec<(String, String)>,
}

#[derive(Template)]
#[template(path = "visitor/payment.html")]
struct PaymentPage {
    ctx: PageContext,
    order: OrderDetail,
    payment: Option<PaymentView>,
    pending: bool,
    methods: [PaymentMethod; 6],
}

#[derive(Template)]
#[template(path = "partials/payment_status.html")]
struct PaymentStatusPartial {
    order: OrderDetail,
    payment: Option<PaymentView>,
}

#[derive(Debug, Default, Deserialize)]
pub struct MethodForm {
    #[serde(default)]
    method: String,
}

pub async fn index(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
) -> AppResult<Html<String>> {
    render(&OrdersPage {
        ctx: member.page("Pesanan Saya").await?,
        contracts: contracts::list_open_for_visitor(&state.pool, member.user.id).await?,
        orders: orders::list_for_visitor(&state.pool, member.user.id).await?,
    })
}

pub async fn show(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find_for_visitor(&state.pool, member.user.id, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let payment = order.payment.as_ref().and_then(PaymentView::from_active);
    let timeline = order
        .events
        .iter()
        .map(|event| {
            (
                jakarta_text(event.created_at),
                event.description.clone().unwrap_or_default(),
            )
        })
        .collect();
    let page = OrderPage {
        ctx: member.page(&format!("Pesanan {code}")).await?,
        order,
        payment,
        timeline,
    };
    Ok(render(&page)?.into_response())
}

pub async fn cancel(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find_for_visitor(&state.pool, member.user.id, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    if let Some(payment) = order
        .payment
        .as_ref()
        .filter(|_| order.has_pending_charge())
        && let Err(error) = state.midtrans.cancel(&payment.midtrans_order_id).await
        && !error.is_not_found()
    {
        tracing::warn!(%error, order = %code, "pembatalan tagihan Midtrans gagal");
        session::flash(member.session(), FlashKind::Error, CANCEL_PREVIOUS_FAILED).await?;
        return Ok(Redirect::to(&format!("/pesanan/{code}")).into_response());
    }
    match orders::cancel_by_visitor(&state.pool, member.user.id, &code).await {
        Ok(()) => {
            session::flash(
                member.session(),
                FlashKind::Success,
                "Pesanan berhasil dibatalkan.",
            )
            .await?
        }
        Err(ActionError::Rule(message)) => {
            session::flash(member.session(), FlashKind::Error, message).await?
        }
        Err(ActionError::NotFound) => return Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => return Err(error.into()),
    }
    Ok(Redirect::to(&format!("/pesanan/{code}")).into_response())
}

pub async fn payment(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find_for_visitor(&state.pool, member.user.id, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    if !order.is_pending_payment() {
        return Ok(Redirect::to(&format!("/pesanan/{code}")).into_response());
    }
    let payment = order.payment.as_ref().and_then(PaymentView::from_active);
    let pending = payment.as_ref().is_some_and(PaymentView::is_pending);
    let page = PaymentPage {
        ctx: member.page("Pembayaran").await?,
        order,
        payment,
        pending,
        methods: PaymentMethod::ALL,
    };
    Ok(render(&page)?.into_response())
}

pub async fn charge(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(code): Path<String>,
    Form(form): Form<MethodForm>,
) -> AppResult<Response> {
    let back = Redirect::to(&format!("/pembayaran/{code}")).into_response();
    let Ok(method) = form.method.parse::<PaymentMethod>() else {
        session::flash(
            member.session(),
            FlashKind::Error,
            "Pilih metode pembayaran.",
        )
        .await?;
        return Ok(back);
    };
    if !state.midtrans.config().is_configured() {
        session::flash(member.session(), FlashKind::Error, PAYMENT_UNAVAILABLE).await?;
        return Ok(back);
    }
    let bank = method.is_virtual_account().then(|| method.code());
    let plan = match payments::begin_attempt(
        &state.pool,
        member.user.id,
        &code,
        method.payment_type(),
        bank,
    )
    .await
    {
        Ok(plan) => plan,
        Err(ActionError::Rule(message)) => {
            session::flash(member.session(), FlashKind::Error, message).await?;
            return Ok(Redirect::to(&format!("/pesanan/{code}")).into_response());
        }
        Err(ActionError::NotFound) => return Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => return Err(error.into()),
    };
    if let Some(previous) = &plan.previous_pending {
        if let Err(error) = state.midtrans.cancel(previous).await
            && !error.is_not_found()
        {
            tracing::warn!(%error, previous, "pembatalan tagihan sebelumnya gagal");
            payments::record_charge_failure(&state.pool, plan.attempt_id, &error.to_string())
                .await?;
            session::flash(member.session(), FlashKind::Error, CANCEL_PREVIOUS_FAILED).await?;
            return Ok(back);
        }
        payments::mark_superseded(&state.pool, previous).await?;
    }
    let expiry = state.config.business.payment_expiry_minutes;
    let request = ChargeRequest {
        order_id: plan.midtrans_order_id.clone(),
        gross_amount: plan.amount,
        item_id: plan.order_code.clone(),
        item_name: plan.item_name.clone(),
        customer: Customer {
            first_name: plan.customer_name.clone(),
            email: plan.customer_email.clone(),
            phone: plan.customer_phone.clone(),
        },
        method,
        expiry_minutes: expiry,
    };
    match state.midtrans.charge(&request).await {
        Ok(response) => {
            let instruction = serde_json::to_value(&response.instruction).unwrap_or(Value::Null);
            payments::record_charge(
                &state.pool,
                &plan,
                ChargeRecord {
                    transaction_id: response.transaction_id.as_deref(),
                    status: response.status,
                    instruction,
                    raw: &response.raw,
                    expires_at: Utc::now() + Duration::minutes(i64::from(expiry)),
                },
            )
            .await?;
        }
        Err(error) => {
            tracing::warn!(%error, order = %code, "charge Midtrans gagal");
            payments::record_charge_failure(&state.pool, plan.attempt_id, &error.to_string())
                .await?;
            session::flash(member.session(), FlashKind::Error, CHARGE_FAILED).await?;
        }
    }
    Ok(back)
}

pub async fn payment_status(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find_for_visitor(&state.pool, member.user.id, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    if !order.is_pending_payment() {
        return Ok(([(HX_REDIRECT, format!("/pesanan/{code}"))], "").into_response());
    }
    let payment = order.payment.as_ref().and_then(PaymentView::from_active);
    Ok(render(&PaymentStatusPartial { order, payment })?.into_response())
}

pub async fn refresh(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(code): Path<String>,
) -> AppResult<Response> {
    let Some(order) = orders::find_for_visitor(&state.pool, member.user.id, &code).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let Some(active) = order
        .payment
        .as_ref()
        .filter(|_| order.has_pending_charge())
    else {
        return Ok(Redirect::to(&format!("/pesanan/{code}")).into_response());
    };
    match crate::jobs::reconcile_one(&state, &active.midtrans_order_id).await {
        Ok(true) => {
            session::flash(
                member.session(),
                FlashKind::Success,
                "Status pembayaran diperbarui.",
            )
            .await?
        }
        Ok(false) => {
            session::flash(
                member.session(),
                FlashKind::Success,
                "Pembayaran belum diterima.",
            )
            .await?
        }
        Err(error) => {
            tracing::warn!(%error, order = %code, "pengecekan status pembayaran gagal");
            session::flash(
                member.session(),
                FlashKind::Error,
                "Status pembayaran belum dapat dicek.",
            )
            .await?;
        }
    }
    Ok(Redirect::to(&format!("/pembayaran/{code}")).into_response())
}
