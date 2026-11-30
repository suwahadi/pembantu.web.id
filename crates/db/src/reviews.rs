use chrono::{DateTime, Utc};
use domain::bank::mask_account_no;
use domain::verification::{Decision, VerificationStatus};
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::error::{ActionError, DbError};
use crate::notifications;

struct ReviewNotice {
    user_id: i64,
    name: String,
    public_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WorkerReviewRow {
    pub public_id: String,
    pub name: String,
    pub photo_path: Option<String>,
    pub category_name: String,
    pub agency_name: String,
    pub agency_status: String,
    pub verification_status: String,
    pub rejection_reason: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl WorkerReviewRow {
    pub fn status_label(&self) -> &'static str {
        verification_label(&self.verification_status)
    }

    pub fn agency_status_label(&self) -> &'static str {
        verification_label(&self.agency_status)
    }

    pub fn initial(&self) -> String {
        self.name
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReviewRequest<'a> {
    pub decision: Decision,
    pub reason: &'a str,
    pub admin_user_id: i64,
}

impl ReviewRequest<'_> {
    fn stored_reason(&self) -> Option<String> {
        let reason = self.reason.trim();
        (self.decision == Decision::Reject && !reason.is_empty()).then(|| reason.to_owned())
    }
}

pub async fn list_workers(
    pool: &PgPool,
    status: Option<VerificationStatus>,
) -> Result<Vec<WorkerReviewRow>, DbError> {
    let status = status.map(VerificationStatus::code);
    let rows = sqlx::query_as!(
        WorkerReviewRow,
        "SELECT w.public_id, w.name, w.photo_path, c.name AS category_name, a.company_name AS agency_name,
                a.verification_status AS agency_status, w.verification_status, w.rejection_reason, w.updated_at
         FROM workers w
         JOIN agencies a ON a.id = w.agency_id
         JOIN service_categories c ON c.id = w.category_id
         WHERE ($1::text IS NULL OR w.verification_status = $1)
         ORDER BY (w.verification_status = 'unverified') DESC, w.updated_at DESC",
        status
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn review_agency(
    pool: &PgPool,
    agency_id: i64,
    request: ReviewRequest<'_>,
) -> Result<VerificationStatus, ActionError> {
    let mut tx = pool.begin().await?;
    let current = sqlx::query!(
        "SELECT verification_status, user_id, company_name FROM agencies WHERE id = $1 FOR UPDATE",
        agency_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    let (from, to) = decide(&current.verification_status, request)?;
    let notice = ReviewNotice {
        user_id: current.user_id,
        name: current.company_name,
        public_id: None,
    };
    sqlx::query!(
        "UPDATE agencies SET verification_status = $2, rejection_reason = $3,
                verified_at = CASE WHEN $2 = 'verified' THEN now() ELSE NULL END, verified_by = $4
         WHERE id = $1",
        agency_id,
        to.code(),
        request.stored_reason(),
        request.admin_user_id
    )
    .execute(&mut *tx)
    .await?;
    finish(tx, "agency", agency_id, from, to, request, notice).await?;
    Ok(to)
}

pub async fn review_worker(
    pool: &PgPool,
    public_id: &str,
    request: ReviewRequest<'_>,
) -> Result<VerificationStatus, ActionError> {
    let mut tx = pool.begin().await?;
    let current = sqlx::query!(
        "SELECT w.id, w.verification_status, w.name, w.public_id, a.user_id AS agency_user_id
         FROM workers w JOIN agencies a ON a.id = w.agency_id
         WHERE w.public_id = $1 FOR UPDATE OF w",
        public_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    let (from, to) = decide(&current.verification_status, request)?;
    sqlx::query!(
        "UPDATE workers SET verification_status = $2, rejection_reason = $3,
                verified_at = CASE WHEN $2 = 'verified' THEN now() ELSE NULL END, verified_by = $4
         WHERE id = $1",
        current.id,
        to.code(),
        request.stored_reason(),
        request.admin_user_id
    )
    .execute(&mut *tx)
    .await?;
    let notice = ReviewNotice {
        user_id: current.agency_user_id,
        name: current.name,
        public_id: Some(current.public_id),
    };
    finish(tx, "worker", current.id, from, to, request, notice).await?;
    Ok(to)
}

pub async fn review_bank_account(
    pool: &PgPool,
    bank_account_id: i64,
    request: ReviewRequest<'_>,
) -> Result<VerificationStatus, ActionError> {
    let mut tx = pool.begin().await?;
    let current = sqlx::query!(
        r#"SELECT b.verified_status, b.bank_name, b.account_no, COALESCE(b.user_id, a.user_id) AS "owner_user_id?"
           FROM bank_accounts b LEFT JOIN agencies a ON a.id = b.agency_id
           WHERE b.id = $1 AND b.deleted_at IS NULL FOR UPDATE OF b"#,
        bank_account_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ActionError::NotFound)?;
    let (from, to) = decide(&current.verified_status, request)?;
    let owner_user_id = current
        .owner_user_id
        .ok_or_else(|| ActionError::Db(DbError::InvalidData("rekening tanpa pemilik".into())))?;
    let notice = ReviewNotice {
        user_id: owner_user_id,
        name: format!(
            "{} {}",
            current.bank_name,
            mask_account_no(&current.account_no)
        ),
        public_id: None,
    };
    sqlx::query!(
        "UPDATE bank_accounts SET verified_status = $2, admin_note = $3,
                verified_at = CASE WHEN $2 = 'verified' THEN now() ELSE NULL END, verified_by = $4
         WHERE id = $1",
        bank_account_id,
        to.code(),
        request.stored_reason(),
        request.admin_user_id
    )
    .execute(&mut *tx)
    .await?;
    if to != VerificationStatus::Verified {
        sqlx::query!(
            "UPDATE users SET primary_bank_account_id = NULL WHERE primary_bank_account_id = $1",
            bank_account_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE agencies SET primary_bank_account_id = NULL WHERE primary_bank_account_id = $1",
            bank_account_id
        )
        .execute(&mut *tx)
        .await?;
    }
    finish(
        tx,
        "bank_account",
        bank_account_id,
        from,
        to,
        request,
        notice,
    )
    .await?;
    Ok(to)
}

fn decide(
    current: &str,
    request: ReviewRequest<'_>,
) -> Result<(VerificationStatus, VerificationStatus), ActionError> {
    let from = current
        .parse::<VerificationStatus>()
        .map_err(|error| ActionError::Db(DbError::InvalidData(error.to_string())))?;
    let to = from.review(request.decision, request.reason)?;
    Ok((from, to))
}

async fn finish(
    mut tx: Transaction<'_, Postgres>,
    entity_type: &str,
    entity_id: i64,
    from: VerificationStatus,
    to: VerificationStatus,
    request: ReviewRequest<'_>,
    notice: ReviewNotice,
) -> Result<(), sqlx::Error> {
    let action = format!("{entity_type}_{}", to.code());
    notifications::notify(
        &mut tx,
        notice.user_id,
        &action,
        json!({ "name": notice.name, "reason": request.stored_reason(), "public_id": notice.public_id }),
    )
    .await?;
    audit::record(
        &mut *tx,
        AuditEntry {
            action: &action,
            entity_type,
            entity_id,
            actor_user_id: Some(request.admin_user_id),
            actor_role: Some("admin"),
            before: Some(json!({ "status": from.code() })),
            after: Some(json!({ "status": to.code(), "reason": request.stored_reason() })),
        },
    )
    .await?;
    tx.commit().await
}

pub(crate) fn verification_label(code: &str) -> &'static str {
    code.parse::<VerificationStatus>()
        .map_or("-", VerificationStatus::label)
}
