use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Redirect, Response};
use chrono::{Duration, Months, Utc};
use db::contracts::{self, CheckoutWorker, NewContract};
use db::error::ActionError;
use domain::checkout::{CheckoutInput, CheckoutOptions, CheckoutStep, STANDARD_TERMS};
use domain::pricing::{self, PriceQuote, QuoteRequest};
use domain::validation::FieldErrors;
use domain::worker::PricingType;
use serde::Deserialize;

use crate::error::{AppResult, StatusPage};
use crate::extract::{Member, VisitorOnly};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render, today_in_jakarta};

const STEP_SCHEDULE: u8 = 1;
const STEP_LOCATION: u8 = 2;
const STEP_REVIEW: u8 = 3;
const CONTRACT_SENT: &str =
    "Kontrak terkirim. Agency akan meninjau dan menyetujuinya sebelum Anda membayar.";

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CheckoutForm {
    #[serde(default)]
    step: u8,
    #[serde(default)]
    action: String,
    #[serde(default)]
    scheme: String,
    #[serde(default)]
    start_date: String,
    #[serde(default)]
    end_date: String,
    #[serde(default)]
    location_id: String,
    #[serde(default)]
    work_address: String,
    #[serde(default)]
    scope_of_work: String,
    #[serde(default)]
    work_days: String,
    #[serde(default)]
    work_hours: String,
    #[serde(default)]
    agree: Option<String>,
}

impl CheckoutForm {
    fn input(&self) -> CheckoutInput {
        CheckoutInput {
            scheme: self.scheme.clone(),
            start_date: self.start_date.clone(),
            end_date: self.end_date.clone(),
            location_id: self.location_id.clone(),
            work_address: self.work_address.clone(),
            scope_of_work: self.scope_of_work.clone(),
            work_days: self.work_days.clone(),
            work_hours: self.work_hours.clone(),
        }
    }

    pub fn is_location(&self, id: &i64) -> bool {
        self.location_id == id.to_string()
    }

    pub fn is_scheme(&self, scheme: &PricingType) -> bool {
        self.scheme == scheme.code()
    }
}

#[derive(Template)]
#[template(path = "checkout/wizard.html")]
struct WizardPage {
    ctx: PageContext,
    worker: CheckoutWorker,
    form: CheckoutForm,
    errors: FieldErrors,
    step: u8,
    quote: Option<PriceQuote>,
    terms: &'static str,
    min_date: String,
}

impl WizardPage {
    fn scheme_label(&self) -> &'static str {
        self.form
            .scheme
            .parse::<PricingType>()
            .map_or("-", PricingType::label)
    }

    fn period_text(&self) -> String {
        match (
            self.form.start_date.parse(),
            self.form.end_date.parse().ok(),
        ) {
            (Ok(start), end) => domain::datetime::format_period(start, end),
            (Err(_), _) => String::new(),
        }
    }

    fn city(&self) -> String {
        self.worker
            .areas
            .iter()
            .find(|area| self.form.is_location(&area.location_id))
            .map(|area| area.city.clone())
            .unwrap_or_default()
    }
}

pub async fn start(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(public_id): Path<String>,
) -> AppResult<Response> {
    if let Some(blocked) =
        super::account::guard_verified(&state, &member, &format!("/worker/{public_id}")).await?
    {
        return Ok(blocked);
    }
    let Some(worker) = contracts::find_checkout_worker(&state.pool, &public_id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    if worker.agency_user_id == member.user.id {
        session::flash(
            member.session(),
            FlashKind::Error,
            "Anda tidak dapat memesan tenaga kerja dari agency sendiri.",
        )
        .await?;
        return Ok(Redirect::to(&format!("/worker/{public_id}")).into_response());
    }
    let today = today_in_jakarta();
    let start = today + Duration::days(1);
    let end = start.checked_add_months(Months::new(1)).unwrap_or(start);
    let form = CheckoutForm {
        step: STEP_SCHEDULE,
        scheme: worker
            .default_scheme()
            .map(|scheme| scheme.code().to_owned())
            .unwrap_or_default(),
        start_date: start.to_string(),
        end_date: end.to_string(),
        location_id: worker
            .areas
            .first()
            .map(|area| area.location_id.to_string())
            .unwrap_or_default(),
        ..CheckoutForm::default()
    };
    page(
        &member,
        worker,
        form,
        FieldErrors::new(),
        STEP_SCHEDULE,
        None,
    )
    .await
}

pub async fn submit(
    State(state): State<AppState>,
    member: Member<VisitorOnly>,
    Path(public_id): Path<String>,
    Form(form): Form<CheckoutForm>,
) -> AppResult<Response> {
    if let Some(blocked) =
        super::account::guard_verified(&state, &member, &format!("/worker/{public_id}")).await?
    {
        return Ok(blocked);
    }
    let Some(worker) = contracts::find_checkout_worker(&state.pool, &public_id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let schemes = worker.schemes();
    let areas = worker.area_location_ids();
    let options = CheckoutOptions {
        today: today_in_jakarta(),
        schemes: &schemes,
        area_location_ids: &areas,
    };
    let current = form.step.clamp(STEP_SCHEDULE, STEP_REVIEW);
    if form.action == "back" {
        let previous = current.saturating_sub(1).max(STEP_SCHEDULE);
        return page(&member, worker, form, FieldErrors::new(), previous, None).await;
    }
    if current == STEP_SCHEDULE {
        return match form.input().validate_step(CheckoutStep::Schedule, options) {
            Ok(()) => {
                page(
                    &member,
                    worker,
                    form,
                    FieldErrors::new(),
                    STEP_LOCATION,
                    None,
                )
                .await
            }
            Err(errors) => page(&member, worker, form, errors, STEP_SCHEDULE, None).await,
        };
    }
    let draft = match form.input().validate(options) {
        Ok(draft) => draft,
        Err(errors) => {
            let step = if errors.get("scheme").is_some()
                || errors.get("start_date").is_some()
                || errors.get("end_date").is_some()
            {
                STEP_SCHEDULE
            } else {
                STEP_LOCATION
            };
            return page(&member, worker, form, errors, step, None).await;
        }
    };
    let quote = match quote_for(&state, &worker, &draft) {
        Ok(quote) => quote,
        Err(message) => {
            let mut errors = FieldErrors::new();
            errors.add("end_date", message);
            return page(&member, worker, form, errors, STEP_SCHEDULE, None).await;
        }
    };
    if current == STEP_LOCATION || form.action != "sign" {
        return page(
            &member,
            worker,
            form,
            FieldErrors::new(),
            STEP_REVIEW,
            Some(quote),
        )
        .await;
    }
    if form.agree.is_none() {
        let mut errors = FieldErrors::new();
        errors.add("agree", "Anda harus menyetujui isi kontrak");
        return page(&member, worker, form, errors, STEP_REVIEW, Some(quote)).await;
    }
    let business = state.business();
    let created = contracts::create_signed(
        &state.pool,
        NewContract {
            visitor_user_id: member.user.id,
            worker: &worker,
            draft: &draft,
            quote: &quote,
            fee_bps: business.platform_fee_bps,
            expires_at: Utc::now() + Duration::hours(business.contract_sign_hours),
            today: today_in_jakarta(),
        },
    )
    .await;
    match created {
        Ok(_) => {
            session::flash(member.session(), FlashKind::Success, CONTRACT_SENT).await?;
            Ok(Redirect::to("/pesanan").into_response())
        }
        Err(ActionError::Rule(message)) => {
            let mut errors = FieldErrors::new();
            errors.add("agree", message);
            page(&member, worker, form, errors, STEP_REVIEW, Some(quote)).await
        }
        Err(ActionError::NotFound) => Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => Err(error.into()),
    }
}

fn quote_for(
    state: &AppState,
    worker: &CheckoutWorker,
    draft: &domain::checkout::CheckoutDraft,
) -> Result<PriceQuote, String> {
    let rule = worker
        .rule_for(draft.scheme)
        .ok_or_else(|| "Skema harga tidak tersedia".to_owned())?;
    pricing::quote(QuoteRequest {
        rule,
        area_fee: worker.area_fee(draft.location_id),
        start_date: draft.start_date,
        end_date: draft.end_date,
        fee_bps: state.business().platform_fee_bps,
    })
    .map_err(|error| capitalize(&error.to_string()))
}

fn capitalize(message: &str) -> String {
    let mut chars = message.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

async fn page(
    member: &Member<VisitorOnly>,
    worker: CheckoutWorker,
    mut form: CheckoutForm,
    errors: FieldErrors,
    step: u8,
    quote: Option<PriceQuote>,
) -> AppResult<Response> {
    form.step = step;
    let wizard = WizardPage {
        ctx: member.page("Buat Kontrak").await?,
        worker,
        form,
        errors,
        step,
        quote,
        terms: STANDARD_TERMS,
        min_date: today_in_jakarta().to_string(),
    };
    Ok(render(&wizard)?.into_response())
}
