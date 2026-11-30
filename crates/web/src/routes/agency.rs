use askama::Template;
use axum::Form;
use axum::extract::{Multipart, Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use db::agencies::{self, AgencyRecord};
use db::catalog::{self, CategorySummary, SkillOption};
use db::error::ActionError;
use db::locations::{self, LocationOption};
use db::workers::{self, AgencyWorkerRow, EditableWorker};
use domain::agency::AgencyProfileInput;
use domain::money::MoneyIdr;
use domain::validation::FieldErrors;
use domain::verification::VerificationStatus;
use domain::worker::{AreaRowInput, PricingRowInput, PricingType, WorkerInput, WorkerOptions};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, StatusPage};
use crate::extract::{AgencyOnly, Member};
use crate::multipart::MultipartForm;
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::storage::WORKER_PHOTO_DIR;
use crate::uploads::{self, Upload};
use crate::views::{PageContext, render, today_in_jakarta};

const PRICING_COLUMNS: [&str; 6] = [
    "pricing_type",
    "pricing_price",
    "pricing_min_order",
    "pricing_min_duration",
    "pricing_max_duration",
    "pricing_description",
];
const AREA_COLUMNS: [&str; 4] = ["area_location", "area_radius", "area_fee", "area_notes"];
const WORKER_CREATED: &str = "Tenaga kerja berhasil ditambahkan dan menunggu verifikasi admin.";
const WORKER_UPDATED: &str = "Data tenaga kerja berhasil diperbarui.";
const WORKER_REVERIFY: &str = "Data tenaga kerja diperbarui. Karena identitas berubah, tenaga kerja menunggu verifikasi ulang admin.";
const PHOTO_REMOVED: &str = "Foto tenaga kerja dihapus.";
const COMPANY_SAVED: &str = "Profil agency berhasil diperbarui.";

#[derive(Debug, Clone, Serialize)]
pub struct PricingRow {
    pricing_type: String,
    price: String,
    min_order: String,
    min_duration: String,
    max_duration: String,
    description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AreaRow {
    location_id: String,
    radius_km: String,
    additional_fee: String,
    notes: String,
}

#[derive(Debug, Clone)]
pub struct WorkerFormState {
    pub name: String,
    pub gender: String,
    pub birth_date: String,
    pub category_id: String,
    pub bio: String,
    pub experience_years: String,
    pub is_available: bool,
    pub is_active: bool,
    pub skill_ids: Vec<String>,
    pub primary_skill: String,
    pub pricings: Vec<PricingRow>,
    pub default_pricing: usize,
    pub areas: Vec<AreaRow>,
    pub primary_area: usize,
    pub photo_path: Option<String>,
}

#[derive(Serialize)]
struct AlpineState<'a> {
    category: &'a str,
    pricings: &'a [PricingRow],
    areas: &'a [AreaRow],
    #[serde(rename = "defaultPricing")]
    default_pricing: usize,
    #[serde(rename = "primaryArea")]
    primary_area: usize,
}

impl WorkerFormState {
    fn blank() -> Self {
        Self {
            name: String::new(),
            gender: String::new(),
            birth_date: String::new(),
            category_id: String::new(),
            bio: String::new(),
            experience_years: String::new(),
            is_available: true,
            is_active: true,
            skill_ids: Vec::new(),
            primary_skill: String::new(),
            pricings: vec![PricingRow {
                pricing_type: PricingType::Monthly.code().to_owned(),
                price: String::new(),
                min_order: String::new(),
                min_duration: String::new(),
                max_duration: String::new(),
                description: String::new(),
            }],
            default_pricing: 0,
            areas: vec![AreaRow {
                location_id: String::new(),
                radius_km: String::new(),
                additional_fee: String::new(),
                notes: String::new(),
            }],
            primary_area: 0,
            photo_path: None,
        }
    }

    fn from_editable(worker: &EditableWorker) -> Self {
        Self {
            name: worker.name.clone(),
            gender: worker.gender.clone().unwrap_or_default(),
            birth_date: worker
                .birth_date
                .map(|date| date.to_string())
                .unwrap_or_default(),
            category_id: worker.category_id.to_string(),
            bio: worker.bio.clone().unwrap_or_default(),
            experience_years: worker.experience_years.to_string(),
            is_available: worker.is_available,
            is_active: worker.is_active,
            skill_ids: worker
                .skills
                .iter()
                .map(|skill| skill.skill_id.to_string())
                .collect(),
            primary_skill: worker
                .skills
                .iter()
                .find(|skill| skill.is_primary)
                .map(|skill| skill.skill_id.to_string())
                .unwrap_or_default(),
            pricings: worker
                .pricings
                .iter()
                .map(|pricing| PricingRow {
                    pricing_type: pricing.pricing_type.clone(),
                    price: plain_money(pricing.price_idr),
                    min_order: optional_money(pricing.min_order_amount_idr),
                    min_duration: pricing
                        .min_duration
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    max_duration: pricing
                        .max_duration
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    description: pricing.description.clone().unwrap_or_default(),
                })
                .collect(),
            default_pricing: worker
                .pricings
                .iter()
                .position(|pricing| pricing.is_default)
                .unwrap_or(0),
            areas: worker
                .areas
                .iter()
                .map(|area| AreaRow {
                    location_id: area.location_id.to_string(),
                    radius_km: area.radius_km.to_string(),
                    additional_fee: optional_money(area.additional_fee_idr),
                    notes: area.notes.clone().unwrap_or_default(),
                })
                .collect(),
            primary_area: worker
                .areas
                .iter()
                .position(|area| area.is_primary)
                .unwrap_or(0),
            photo_path: worker.photo_path.clone(),
        }
    }

    fn from_multipart(form: &MultipartForm, photo_path: Option<String>) -> Self {
        let pricings = (0..form.row_count(&PRICING_COLUMNS))
            .map(|row| PricingRow {
                pricing_type: form.column("pricing_type", row),
                price: form.column("pricing_price", row),
                min_order: form.column("pricing_min_order", row),
                min_duration: form.column("pricing_min_duration", row),
                max_duration: form.column("pricing_max_duration", row),
                description: form.column("pricing_description", row),
            })
            .collect();
        let areas = (0..form.row_count(&AREA_COLUMNS))
            .map(|row| AreaRow {
                location_id: form.column("area_location", row),
                radius_km: form.column("area_radius", row),
                additional_fee: form.column("area_fee", row),
                notes: form.column("area_notes", row),
            })
            .collect();
        Self {
            name: form.text("name"),
            gender: form.text("gender"),
            birth_date: form.text("birth_date"),
            category_id: form.text("category_id"),
            bio: form.text("bio"),
            experience_years: form.text("experience_years"),
            is_available: form.checked("is_available"),
            is_active: form.checked("is_active"),
            skill_ids: form.all("skill_ids"),
            primary_skill: form.text("primary_skill"),
            pricings,
            default_pricing: form.text("default_pricing").parse().unwrap_or(0),
            areas,
            primary_area: form.text("primary_area").parse().unwrap_or(0),
            photo_path,
        }
    }

    fn to_input(&self) -> WorkerInput {
        WorkerInput {
            name: self.name.clone(),
            gender: self.gender.clone(),
            birth_date: self.birth_date.clone(),
            category_id: self.category_id.clone(),
            bio: self.bio.clone(),
            experience_years: self.experience_years.clone(),
            is_available: self.is_available,
            is_active: self.is_active,
            skill_ids: self.skill_ids.clone(),
            primary_skill: self.primary_skill.clone(),
            pricings: self
                .pricings
                .iter()
                .map(|row| PricingRowInput {
                    pricing_type: row.pricing_type.clone(),
                    price: row.price.clone(),
                    min_order: row.min_order.clone(),
                    min_duration: row.min_duration.clone(),
                    max_duration: row.max_duration.clone(),
                    description: row.description.clone(),
                })
                .collect(),
            default_pricing: self.default_pricing.to_string(),
            areas: self
                .areas
                .iter()
                .map(|row| AreaRowInput {
                    location_id: row.location_id.clone(),
                    radius_km: row.radius_km.clone(),
                    additional_fee: row.additional_fee.clone(),
                    notes: row.notes.clone(),
                })
                .collect(),
            primary_area: self.primary_area.to_string(),
        }
    }

    pub fn alpine_state(&self) -> String {
        let state = AlpineState {
            category: &self.category_id,
            pricings: &self.pricings,
            areas: &self.areas,
            default_pricing: self.default_pricing,
            primary_area: self.primary_area,
        };
        serde_json::to_string(&state).unwrap_or_else(|_| "{}".to_owned())
    }

    pub fn has_skill(&self, id: &i64) -> bool {
        let id = id.to_string();
        self.skill_ids.contains(&id)
    }

    pub fn is_primary_skill(&self, id: &i64) -> bool {
        self.primary_skill == id.to_string()
    }
}

#[derive(Template)]
#[template(path = "agency/workers.html")]
struct WorkersPage {
    ctx: PageContext,
    workers: Vec<AgencyWorkerRow>,
    agency_verified: bool,
}

#[derive(Template)]
#[template(path = "agency/worker_form.html")]
struct WorkerFormPage {
    ctx: PageContext,
    form: WorkerFormState,
    errors: FieldErrors,
    categories: Vec<CategorySummary>,
    skills: Vec<SkillOption>,
    locations: Vec<LocationOption>,
    pricing_types: [PricingType; 4],
    action: String,
    public_id: Option<String>,
    verification: Option<(String, Option<String>)>,
}

#[derive(Debug, Default, Deserialize)]
pub struct CompanyForm {
    #[serde(default)]
    company_name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    business_license_no: String,
    #[serde(default)]
    tax_id: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    location_id: String,
}

#[derive(Template)]
#[template(path = "agency/company.html")]
struct CompanyPage {
    ctx: PageContext,
    form: CompanyForm,
    errors: FieldErrors,
    locations: Vec<LocationOption>,
    verification_status: String,
}

impl CompanyPage {
    fn status_label(&self) -> &'static str {
        self.verification_status
            .parse::<VerificationStatus>()
            .map_or("-", VerificationStatus::label)
    }
}

pub async fn workers_index(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let page = WorkersPage {
        ctx: member.page("Tenaga Kerja").await?,
        workers: workers::list_for_agency(&state.pool, agency.id).await?,
        agency_verified: agency.verification_status == VerificationStatus::Verified.code(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn new_worker(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Response> {
    if let Some(blocked) =
        super::account::guard_verified(&state, &member, "/agency/workers").await?
    {
        return Ok(blocked);
    }
    if agencies::find_by_user(&state.pool, member.user.id)
        .await?
        .is_none()
    {
        return Ok(StatusPage::forbidden().into_response());
    }
    let view = FormView {
        form: WorkerFormState::blank(),
        errors: FieldErrors::new(),
        action: "/agency/workers/create".to_owned(),
        public_id: None,
        verification: None,
    };
    Ok(render_form(&state, &member, "Tambah Tenaga Kerja", view)
        .await?
        .into_response())
}

pub async fn create_worker(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    multipart: Multipart,
) -> AppResult<Response> {
    if let Some(blocked) =
        super::account::guard_verified(&state, &member, "/agency/workers").await?
    {
        return Ok(blocked);
    }
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let Ok(upload) = MultipartForm::read(multipart).await else {
        return Ok(StatusPage::bad_request().into_response());
    };
    let form = WorkerFormState::from_multipart(&upload, None);
    let prepared = prepare(&state, &form, upload.file("photo")).await?;
    let (draft, photo) = match prepared {
        Ok(ready) => ready,
        Err(errors) => {
            let view = FormView {
                form,
                errors,
                action: "/agency/workers/create".to_owned(),
                public_id: None,
                verification: None,
            };
            return Ok(render_form(&state, &member, "Tambah Tenaga Kerja", view)
                .await?
                .into_response());
        }
    };
    let photo_path = store_photo(&state, photo).await?;
    if let Err(error) = workers::create(
        &state.pool,
        agency.id,
        member.user.id,
        &draft,
        photo_path.as_deref(),
    )
    .await
    {
        discard_photo(&state, photo_path.as_deref()).await;
        return Err(error.into());
    }
    session::flash(member.session(), FlashKind::Success, WORKER_CREATED).await?;
    Ok(Redirect::to("/agency/workers").into_response())
}

pub async fn edit_worker(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(public_id): Path<String>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let Some(worker) = workers::find_editable(&state.pool, agency.id, &public_id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let view = FormView {
        form: WorkerFormState::from_editable(&worker),
        errors: FieldErrors::new(),
        action: format!("/agency/workers/{public_id}/edit"),
        verification: Some((
            worker.verification_status.clone(),
            worker.rejection_reason.clone(),
        )),
        public_id: Some(public_id),
    };
    Ok(render_form(&state, &member, "Ubah Tenaga Kerja", view)
        .await?
        .into_response())
}

pub async fn update_worker(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(public_id): Path<String>,
    multipart: Multipart,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let Some(existing) = workers::find_editable(&state.pool, agency.id, &public_id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let Ok(upload) = MultipartForm::read(multipart).await else {
        return Ok(StatusPage::bad_request().into_response());
    };
    let form = WorkerFormState::from_multipart(&upload, existing.photo_path.clone());
    let (draft, photo) = match prepare(&state, &form, upload.file("photo")).await? {
        Ok(ready) => ready,
        Err(errors) => {
            let view = FormView {
                form,
                errors,
                action: format!("/agency/workers/{public_id}/edit"),
                verification: Some((
                    existing.verification_status.clone(),
                    existing.rejection_reason.clone(),
                )),
                public_id: Some(public_id),
            };
            return Ok(render_form(&state, &member, "Ubah Tenaga Kerja", view)
                .await?
                .into_response());
        }
    };
    let new_photo = store_photo(&state, photo).await?;
    let saved = match workers::update(
        &state.pool,
        agency.id,
        member.user.id,
        &public_id,
        &draft,
        new_photo.as_deref(),
    )
    .await
    {
        Ok(saved) => saved,
        Err(error) => {
            discard_photo(&state, new_photo.as_deref()).await;
            return action_failure(error);
        }
    };
    discard_photo(&state, saved.replaced_photo.as_deref()).await;
    let message = if saved.reverification_required {
        WORKER_REVERIFY
    } else {
        WORKER_UPDATED
    };
    session::flash(member.session(), FlashKind::Success, message).await?;
    Ok(Redirect::to("/agency/workers").into_response())
}

pub async fn remove_worker_photo(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Path(public_id): Path<String>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    match workers::remove_photo(&state.pool, agency.id, member.user.id, &public_id).await {
        Ok(removed) => discard_photo(&state, removed.as_deref()).await,
        Err(error) => return action_failure(error),
    }
    session::flash(member.session(), FlashKind::Success, PHOTO_REMOVED).await?;
    Ok(Redirect::to(&format!("/agency/workers/{public_id}/edit")).into_response())
}

pub async fn company(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let form = company_form(&agency);
    render_company(&state, &member, &agency, form, FieldErrors::new()).await
}

pub async fn update_company(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Form(form): Form<CompanyForm>,
) -> AppResult<Response> {
    let Some(agency) = agencies::find_by_user(&state.pool, member.user.id).await? else {
        return Ok(StatusPage::forbidden().into_response());
    };
    let input = AgencyProfileInput {
        company_name: form.company_name.clone(),
        description: form.description.clone(),
        business_license_no: form.business_license_no.clone(),
        tax_id: form.tax_id.clone(),
        phone: form.phone.clone(),
        address: form.address.clone(),
        location_id: form.location_id.clone(),
    };
    let location_ids = locations::ids(&state.pool).await?;
    match input.validate(&location_ids) {
        Ok(draft) => {
            agencies::update_profile(&state.pool, agency.id, member.user.id, &draft).await?;
            session::flash(member.session(), FlashKind::Success, COMPANY_SAVED).await?;
            Ok(Redirect::to("/agency/company").into_response())
        }
        Err(errors) => render_company(&state, &member, &agency, form, errors).await,
    }
}

struct FormView {
    form: WorkerFormState,
    errors: FieldErrors,
    action: String,
    public_id: Option<String>,
    verification: Option<(String, Option<String>)>,
}

async fn render_form(
    state: &AppState,
    member: &Member<AgencyOnly>,
    title: &str,
    view: FormView,
) -> AppResult<Html<String>> {
    render(&WorkerFormPage {
        ctx: member.page(title).await?,
        form: view.form,
        errors: view.errors,
        categories: catalog::active_categories(&state.pool).await?,
        skills: catalog::active_skills(&state.pool).await?,
        locations: locations::list(&state.pool).await?,
        pricing_types: PricingType::ALL,
        action: view.action,
        public_id: view.public_id,
        verification: view.verification,
    })
}

type Prepared = Result<(domain::worker::WorkerDraft, Option<Upload>), FieldErrors>;

async fn prepare(
    state: &AppState,
    form: &WorkerFormState,
    photo: Option<&[u8]>,
) -> AppResult<Prepared> {
    let categories = catalog::active_categories(&state.pool).await?;
    let category_ids: Vec<i64> = categories.iter().map(|category| category.id).collect();
    let selected_category = form.category_id.trim().parse::<i64>().ok();
    let skill_ids: Vec<i64> = catalog::active_skills(&state.pool)
        .await?
        .into_iter()
        .filter(|skill| Some(skill.category_id) == selected_category)
        .map(|skill| skill.id)
        .collect();
    let location_ids = locations::ids(&state.pool).await?;
    let options = WorkerOptions {
        today: today_in_jakarta(),
        category_ids: &category_ids,
        category_skill_ids: &skill_ids,
        location_ids: &location_ids,
    };
    let validated = form.to_input().validate(options);
    let checked_photo = match photo {
        Some(bytes) => Some(uploads::photo(bytes).await),
        None => None,
    };
    Ok(match (validated, checked_photo) {
        (Ok(draft), None) => Ok((draft, None)),
        (Ok(draft), Some(Ok(photo))) => Ok((draft, Some(photo))),
        (Ok(_), Some(Err(error))) => {
            let mut errors = FieldErrors::new();
            errors.add("photo", error.to_string());
            Err(errors)
        }
        (Err(mut errors), photo) => {
            if let Some(Err(error)) = photo {
                errors.add("photo", error.to_string());
            }
            Err(errors)
        }
    })
}

async fn store_photo(state: &AppState, photo: Option<Upload>) -> AppResult<Option<String>> {
    let Some(photo) = photo else {
        return Ok(None);
    };
    let path = state
        .storage
        .save_upload(WORKER_PHOTO_DIR, &photo)
        .await
        .map_err(AppError::Storage)?;
    Ok(Some(path))
}

async fn discard_photo(state: &AppState, path: Option<&str>) {
    if let Some(path) = path {
        state.storage.delete(path).await;
    }
}

fn action_failure(error: ActionError) -> AppResult<Response> {
    match error {
        ActionError::NotFound => Ok(StatusPage::not_found().into_response()),
        ActionError::Rule(message) => Err(AppError::Unexpected(message)),
        ActionError::Db(error) => Err(error.into()),
    }
}

fn company_form(agency: &AgencyRecord) -> CompanyForm {
    CompanyForm {
        company_name: agency.company_name.clone(),
        description: agency.description.clone().unwrap_or_default(),
        business_license_no: agency.business_license_no.clone().unwrap_or_default(),
        tax_id: agency.tax_id.clone().unwrap_or_default(),
        phone: agency.phone.clone().unwrap_or_default(),
        address: agency.address.clone().unwrap_or_default(),
        location_id: agency
            .location_id
            .map(|id| id.to_string())
            .unwrap_or_default(),
    }
}

async fn render_company(
    state: &AppState,
    member: &Member<AgencyOnly>,
    agency: &AgencyRecord,
    form: CompanyForm,
    errors: FieldErrors,
) -> AppResult<Response> {
    let page = CompanyPage {
        ctx: member.page("Profil Agency").await?,
        form,
        errors,
        locations: locations::list(&state.pool).await?,
        verification_status: agency.verification_status.clone(),
    };
    Ok(render(&page)?.into_response())
}

fn plain_money(amount: i64) -> String {
    MoneyIdr::new(amount)
        .map(MoneyIdr::plain)
        .unwrap_or_default()
}

fn optional_money(amount: i64) -> String {
    if amount == 0 {
        String::new()
    } else {
        plain_money(amount)
    }
}
