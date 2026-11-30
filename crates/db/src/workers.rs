use chrono::{DateTime, NaiveDate, Utc};
use domain::money::MoneyIdr;
use domain::verification::VerificationStatus;
use domain::worker::{IdentitySnapshot, WorkerDraft, generate_public_id, requires_reverification};
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::error::{ActionError, DbError, violated_constraint};
use crate::notifications;

const WORKER_ENTITY: &str = "worker";

const PUBLIC_ID_CONSTRAINT: &str = "workers_public_id_key";
const PUBLIC_ID_ATTEMPTS: usize = 5;

#[derive(Debug, Clone)]
pub struct AgencyWorkerRow {
    pub public_id: String,
    pub name: String,
    pub photo_path: Option<String>,
    pub category_name: String,
    pub verification_status: String,
    pub is_active: bool,
    pub is_available: bool,
    pub min_price_idr: i64,
    pub updated_at: DateTime<Utc>,
}

impl AgencyWorkerRow {
    pub fn status_label(&self) -> &'static str {
        self.verification_status
            .parse::<VerificationStatus>()
            .map_or("-", VerificationStatus::label)
    }

    pub fn is_verified(&self) -> bool {
        self.verification_status == VerificationStatus::Verified.code()
    }

    pub fn is_rejected(&self) -> bool {
        self.verification_status == VerificationStatus::Rejected.code()
    }

    pub fn min_price(&self) -> MoneyIdr {
        MoneyIdr::new(self.min_price_idr).unwrap_or_default()
    }

    pub fn initial(&self) -> String {
        domain::worker::name_initials(&self.name)
    }
}

#[derive(Debug, Clone)]
pub struct EditableSkill {
    pub skill_id: i64,
    pub is_primary: bool,
}

#[derive(Debug, Clone)]
pub struct EditablePricing {
    pub pricing_type: String,
    pub price_idr: i64,
    pub min_order_amount_idr: i64,
    pub min_duration: Option<i32>,
    pub max_duration: Option<i32>,
    pub description: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct EditableArea {
    pub location_id: i64,
    pub radius_km: i32,
    pub additional_fee_idr: i64,
    pub notes: Option<String>,
    pub is_primary: bool,
}

#[derive(Debug, Clone)]
pub struct EditableWorker {
    pub id: i64,
    pub public_id: String,
    pub name: String,
    pub gender: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub category_id: i64,
    pub bio: Option<String>,
    pub experience_years: i32,
    pub is_available: bool,
    pub is_active: bool,
    pub photo_path: Option<String>,
    pub verification_status: String,
    pub rejection_reason: Option<String>,
    pub skills: Vec<EditableSkill>,
    pub pricings: Vec<EditablePricing>,
    pub areas: Vec<EditableArea>,
}

#[derive(Debug, Clone)]
pub struct SavedWorker {
    pub public_id: String,
    pub replaced_photo: Option<String>,
    pub reverification_required: bool,
}

pub async fn list_for_agency(
    pool: &PgPool,
    agency_id: i64,
) -> Result<Vec<AgencyWorkerRow>, DbError> {
    let rows = sqlx::query_as!(
        AgencyWorkerRow,
        "SELECT w.public_id, w.name, w.photo_path, c.name AS category_name, w.verification_status,
                w.is_active, w.is_available, w.min_price_idr, w.updated_at
         FROM workers w JOIN service_categories c ON c.id = w.category_id
         WHERE w.agency_id = $1 ORDER BY w.created_at DESC",
        agency_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_editable(
    pool: &PgPool,
    agency_id: i64,
    public_id: &str,
) -> Result<Option<EditableWorker>, DbError> {
    let Some(row) = sqlx::query!(
        "SELECT id, public_id, name, gender, birth_date, category_id, bio, experience_years, is_available,
                is_active, photo_path, verification_status, rejection_reason
         FROM workers WHERE agency_id = $1 AND public_id = $2",
        agency_id,
        public_id
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    let skills = sqlx::query_as!(
        EditableSkill,
        "SELECT skill_id, is_primary FROM worker_skills WHERE worker_id = $1 ORDER BY sort_order",
        row.id
    )
    .fetch_all(pool)
    .await?;
    let pricings = sqlx::query_as!(
        EditablePricing,
        "SELECT pricing_type, price_idr, min_order_amount_idr, min_duration, max_duration, description, is_default
         FROM worker_service_pricings WHERE worker_id = $1 ORDER BY sort_order",
        row.id
    )
    .fetch_all(pool)
    .await?;
    let areas = sqlx::query_as!(
        EditableArea,
        "SELECT location_id, radius_km, additional_fee_idr, notes, is_primary
         FROM worker_service_areas WHERE worker_id = $1 ORDER BY is_primary DESC, id",
        row.id
    )
    .fetch_all(pool)
    .await?;
    Ok(Some(EditableWorker {
        id: row.id,
        public_id: row.public_id,
        name: row.name,
        gender: row.gender,
        birth_date: row.birth_date,
        category_id: row.category_id,
        bio: row.bio,
        experience_years: row.experience_years,
        is_available: row.is_available,
        is_active: row.is_active,
        photo_path: row.photo_path,
        verification_status: row.verification_status,
        rejection_reason: row.rejection_reason,
        skills,
        pricings,
        areas,
    }))
}

pub async fn create(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    draft: &WorkerDraft,
    photo_path: Option<&str>,
) -> Result<String, DbError> {
    let mut last_error = None;
    for _ in 0..PUBLIC_ID_ATTEMPTS {
        let public_id = generate_public_id();
        match try_create(
            pool,
            agency_id,
            actor_user_id,
            draft,
            photo_path,
            &public_id,
        )
        .await
        {
            Ok(()) => return Ok(public_id),
            Err(error) if violated_constraint(&error) == Some(PUBLIC_ID_CONSTRAINT) => {
                last_error = Some(error)
            }
            Err(error) => return Err(error.into()),
        }
    }
    Err(last_error.map_or_else(|| DbError::InvalidData("public_id".into()), DbError::Sqlx))
}

async fn try_create(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    draft: &WorkerDraft,
    photo_path: Option<&str>,
    public_id: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let worker_id = sqlx::query_scalar!(
        "INSERT INTO workers (public_id, agency_id, category_id, location_id, name, gender, birth_date, photo_path,
                              bio, experience_years, is_available, is_active, min_price_idr)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING id",
        public_id,
        agency_id,
        draft.category_id,
        draft.primary_location_id(),
        draft.name,
        draft.gender.map(|gender| gender.code()),
        draft.birth_date,
        photo_path,
        draft.bio,
        draft.experience_years,
        draft.is_available,
        draft.is_active,
        draft.min_price().amount()
    )
    .fetch_one(&mut *tx)
    .await?;
    replace_children(&mut tx, worker_id, draft).await?;
    notifications::notify_admins_pending(&mut tx, WORKER_ENTITY, worker_id, &draft.name).await?;
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "worker_created",
            entity_type: "worker",
            entity_id: worker_id,
            actor_user_id: Some(actor_user_id),
            actor_role: Some("agency"),
            before: None,
            after: Some(json!({ "public_id": public_id, "name": draft.name })),
        },
    )
    .await?;
    tx.commit().await
}

pub async fn update(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    public_id: &str,
    draft: &WorkerDraft,
    new_photo: Option<&str>,
) -> Result<SavedWorker, ActionError> {
    let mut tx = pool.begin().await?;
    let current = sqlx::query!(
        "SELECT id, name, category_id, photo_path, verification_status FROM workers
         WHERE agency_id = $1 AND public_id = $2 FOR UPDATE",
        agency_id,
        public_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    let photo_path = new_photo
        .map(str::to_owned)
        .or_else(|| current.photo_path.clone());
    let before = IdentitySnapshot {
        name: &current.name,
        category_id: current.category_id,
        photo_path: current.photo_path.as_deref(),
    };
    let after = IdentitySnapshot {
        name: &draft.name,
        category_id: draft.category_id,
        photo_path: photo_path.as_deref(),
    };
    let reverify =
        current.verification_status == "verified" && requires_reverification(before, after);
    sqlx::query!(
        "UPDATE workers SET category_id = $2, location_id = $3, name = $4, gender = $5, birth_date = $6,
                photo_path = $7, bio = $8, experience_years = $9, is_available = $10, is_active = $11,
                min_price_idr = $12,
                verification_status = CASE WHEN $13 THEN 'unverified' ELSE verification_status END,
                verified_at = CASE WHEN $13 THEN NULL ELSE verified_at END
         WHERE id = $1",
        current.id,
        draft.category_id,
        draft.primary_location_id(),
        draft.name,
        draft.gender.map(|gender| gender.code()),
        draft.birth_date,
        photo_path,
        draft.bio,
        draft.experience_years,
        draft.is_available,
        draft.is_active,
        draft.min_price().amount(),
        reverify
    )
    .execute(&mut *tx)
    .await?;
    replace_children(&mut tx, current.id, draft).await?;
    if reverify || current.verification_status == VerificationStatus::Unverified.code() {
        notifications::notify_admins_pending(&mut tx, WORKER_ENTITY, current.id, &draft.name)
            .await?;
    }
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "worker_updated",
            entity_type: "worker",
            entity_id: current.id,
            actor_user_id: Some(actor_user_id),
            actor_role: Some("agency"),
            before: Some(json!({ "name": current.name, "category_id": current.category_id })),
            after: Some(json!({ "name": draft.name, "category_id": draft.category_id, "reverify": reverify })),
        },
    )
    .await?;
    tx.commit().await?;
    let replaced_photo = new_photo.and(current.photo_path);
    Ok(SavedWorker {
        public_id: public_id.to_owned(),
        replaced_photo,
        reverification_required: reverify,
    })
}

async fn replace_children(
    tx: &mut Transaction<'_, Postgres>,
    worker_id: i64,
    draft: &WorkerDraft,
) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM worker_skills WHERE worker_id = $1", worker_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query!(
        "DELETE FROM worker_service_pricings WHERE worker_id = $1",
        worker_id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "DELETE FROM worker_service_areas WHERE worker_id = $1",
        worker_id
    )
    .execute(&mut **tx)
    .await?;
    for (position, skill) in draft.skills.iter().enumerate() {
        sqlx::query!(
            "INSERT INTO worker_skills (worker_id, skill_id, is_primary, sort_order) VALUES ($1, $2, $3, $4)",
            worker_id,
            skill.skill_id,
            skill.is_primary,
            sort_order(position)
        )
        .execute(&mut **tx)
        .await?;
    }
    for (position, pricing) in draft.pricings.iter().enumerate() {
        sqlx::query!(
            "INSERT INTO worker_service_pricings (worker_id, pricing_type, price_idr, min_order_amount_idr,
                    min_duration, max_duration, description, is_default, sort_order)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            worker_id,
            pricing.pricing_type.code(),
            pricing.price.amount(),
            pricing.min_order.amount(),
            pricing.min_duration,
            pricing.max_duration,
            pricing.description,
            pricing.is_default,
            sort_order(position)
        )
        .execute(&mut **tx)
        .await?;
    }
    for area in &draft.areas {
        sqlx::query!(
            "INSERT INTO worker_service_areas (worker_id, location_id, is_primary, radius_km, additional_fee_idr, notes)
             VALUES ($1, $2, $3, $4, $5, $6)",
            worker_id,
            area.location_id,
            area.is_primary,
            area.radius_km,
            area.additional_fee.amount(),
            area.notes
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn remove_photo(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    public_id: &str,
) -> Result<Option<String>, ActionError> {
    let mut tx = pool.begin().await?;
    let current = sqlx::query!(
        "SELECT id, name, photo_path, verification_status FROM workers WHERE agency_id = $1 AND public_id = $2 FOR UPDATE",
        agency_id,
        public_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    if current.photo_path.is_none() {
        return Ok(None);
    }
    sqlx::query!(
        "UPDATE workers SET photo_path = NULL,
                verification_status = CASE WHEN verification_status = 'verified' THEN 'unverified' ELSE verification_status END
         WHERE id = $1",
        current.id
    )
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "worker_photo_removed",
            entity_type: "worker",
            entity_id: current.id,
            actor_user_id: Some(actor_user_id),
            actor_role: Some("agency"),
            before: Some(json!({ "verification_status": current.verification_status })),
            after: None,
        },
    )
    .await?;
    if current.verification_status == VerificationStatus::Verified.code() {
        notifications::notify_admins_pending(&mut tx, WORKER_ENTITY, current.id, &current.name)
            .await?;
    }
    tx.commit().await?;
    Ok(current.photo_path)
}

fn sort_order(position: usize) -> i32 {
    i32::try_from(position).unwrap_or(i32::MAX)
}
