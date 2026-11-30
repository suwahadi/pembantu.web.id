use chrono::{DateTime, Utc};
use domain::agency::AgencyProfileDraft;
use domain::verification::VerificationStatus;
use serde_json::json;
use sqlx::PgPool;

use crate::audit::{self, AuditEntry};
use crate::error::DbError;

const AGENCY_ENTITY: &str = "agency";

#[derive(Debug, Clone)]
pub struct AgencySummary {
    pub company_name: String,
    pub verification_status: String,
    pub rejection_reason: Option<String>,
    pub worker_count: i64,
    pub verified_worker_count: i64,
    pub has_verified_bank: bool,
}

impl AgencySummary {
    pub fn verification_label(&self) -> &'static str {
        self.status()
            .map_or("Tidak diketahui", VerificationStatus::label)
    }

    pub fn is_verified(&self) -> bool {
        self.status() == Some(VerificationStatus::Verified)
    }

    pub fn is_rejected(&self) -> bool {
        self.status() == Some(VerificationStatus::Rejected)
    }

    fn status(&self) -> Option<VerificationStatus> {
        self.verification_status.parse().ok()
    }
}

#[derive(Debug, Clone)]
pub struct AgencyRecord {
    pub id: i64,
    pub company_name: String,
    pub description: Option<String>,
    pub business_license_no: Option<String>,
    pub tax_id: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub location_id: Option<i64>,
    pub verification_status: String,
}

#[derive(Debug, Clone)]
pub struct AgencyReviewRow {
    pub id: i64,
    pub company_name: String,
    pub owner_name: String,
    pub owner_email: String,
    pub phone: Option<String>,
    pub business_license_no: Option<String>,
    pub city: Option<String>,
    pub verification_status: String,
    pub rejection_reason: Option<String>,
    pub worker_count: i64,
    pub created_at: DateTime<Utc>,
}

impl AgencyReviewRow {
    pub fn status_label(&self) -> &'static str {
        crate::reviews::verification_label(&self.verification_status)
    }
}

pub async fn find_summary_by_user(
    pool: &PgPool,
    user_id: i64,
) -> Result<Option<AgencySummary>, DbError> {
    let row = sqlx::query_as!(
        AgencySummary,
        r#"SELECT a.company_name, a.verification_status, a.rejection_reason,
                  (SELECT count(*) FROM workers w WHERE w.agency_id = a.id) AS "worker_count!",
                  (SELECT count(*) FROM workers w WHERE w.agency_id = a.id AND w.verification_status = 'verified') AS "verified_worker_count!",
                  EXISTS (SELECT 1 FROM bank_accounts b WHERE b.agency_id = a.id AND b.verified_status = 'verified'
                          AND b.deleted_at IS NULL) AS "has_verified_bank!"
           FROM agencies a WHERE a.user_id = $1"#,
        user_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn find_by_user(pool: &PgPool, user_id: i64) -> Result<Option<AgencyRecord>, DbError> {
    let row = sqlx::query_as!(
        AgencyRecord,
        "SELECT id, company_name, description, business_license_no, tax_id, phone, address, location_id,
                verification_status
         FROM agencies WHERE user_id = $1",
        user_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn update_profile(
    pool: &PgPool,
    agency_id: i64,
    actor_user_id: i64,
    draft: &AgencyProfileDraft,
) -> Result<(), DbError> {
    let mut tx = pool.begin().await?;
    let status = sqlx::query_scalar!(
        "UPDATE agencies SET company_name = $2, description = $3, business_license_no = $4, tax_id = $5,
                phone = $6, address = $7, location_id = $8
         WHERE id = $1 RETURNING verification_status",
        agency_id,
        draft.company_name,
        draft.description,
        draft.business_license_no,
        draft.tax_id,
        draft.phone,
        draft.address,
        draft.location_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if status == VerificationStatus::Unverified.code() {
        crate::notifications::notify_admins_pending(
            &mut tx,
            AGENCY_ENTITY,
            agency_id,
            &draft.company_name,
        )
        .await?;
    }
    audit::record(
        &mut *tx,
        AuditEntry {
            action: "agency_profile_updated",
            entity_type: "agency",
            entity_id: agency_id,
            actor_user_id: Some(actor_user_id),
            actor_role: Some("agency"),
            before: None,
            after: Some(json!({ "company_name": draft.company_name })),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn list_for_review(
    pool: &PgPool,
    status: Option<VerificationStatus>,
) -> Result<Vec<AgencyReviewRow>, DbError> {
    let status = status.map(VerificationStatus::code);
    let rows = sqlx::query_as!(
        AgencyReviewRow,
        r#"SELECT a.id, a.company_name, u.name AS owner_name, u.email::text AS "owner_email!", a.phone,
                  a.business_license_no, l.city AS "city?", a.verification_status, a.rejection_reason,
                  (SELECT count(*) FROM workers w WHERE w.agency_id = a.id) AS "worker_count!", a.created_at
           FROM agencies a
           JOIN users u ON u.id = a.user_id
           LEFT JOIN locations l ON l.id = a.location_id
           WHERE ($1::text IS NULL OR a.verification_status = $1)
           ORDER BY (a.verification_status = 'unverified') DESC, a.created_at DESC"#,
        status
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
