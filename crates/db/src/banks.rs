use chrono::{DateTime, Utc};
use domain::bank::{BankAccountDraft, mask_account_no};
use domain::verification::VerificationStatus;
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::error::{ActionError, DbError};

const BANK_ENTITY: &str = "bank_account";

pub const MAX_ACCOUNTS_PER_OWNER: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    User(i64),
    Agency(i64),
}

impl Owner {
    fn user_id(self) -> Option<i64> {
        match self {
            Owner::User(id) => Some(id),
            Owner::Agency(_) => None,
        }
    }

    fn agency_id(self) -> Option<i64> {
        match self {
            Owner::Agency(id) => Some(id),
            Owner::User(_) => None,
        }
    }

    fn role(self) -> &'static str {
        match self {
            Owner::User(_) => "visitor",
            Owner::Agency(_) => "agency",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BankAccountRow {
    pub id: i64,
    pub bank_name: String,
    pub account_no: String,
    pub account_name: String,
    pub verified_status: String,
    pub admin_note: Option<String>,
    pub is_primary: bool,
}

impl BankAccountRow {
    pub fn masked_account_no(&self) -> String {
        mask_account_no(&self.account_no)
    }

    pub fn status_label(&self) -> &'static str {
        self.verified_status
            .parse::<VerificationStatus>()
            .map_or("Tidak diketahui", VerificationStatus::label)
    }

    pub fn is_verified(&self) -> bool {
        self.verified_status == VerificationStatus::Verified.code()
    }

    pub fn is_rejected(&self) -> bool {
        self.verified_status == VerificationStatus::Rejected.code()
    }
}

#[derive(Debug, Clone)]
pub struct BankReviewRow {
    pub id: i64,
    pub owner_label: String,
    pub owner_kind: String,
    pub bank_name: String,
    pub account_no: String,
    pub account_name: String,
    pub verified_status: String,
    pub admin_note: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl BankReviewRow {
    pub fn status_label(&self) -> &'static str {
        self.verified_status
            .parse::<VerificationStatus>()
            .map_or("Tidak diketahui", VerificationStatus::label)
    }
}

pub async fn list(pool: &PgPool, owner: Owner) -> Result<Vec<BankAccountRow>, DbError> {
    let rows = sqlx::query_as!(
        BankAccountRow,
        r#"SELECT b.id, b.bank_name, b.account_no, b.account_name, b.verified_status, b.admin_note,
                  COALESCE(b.id = COALESCE(u.primary_bank_account_id, a.primary_bank_account_id), false) AS "is_primary!"
           FROM bank_accounts b
           LEFT JOIN users u ON u.id = b.user_id
           LEFT JOIN agencies a ON a.id = b.agency_id
           WHERE b.deleted_at IS NULL
             AND (b.user_id = $1 OR b.agency_id = $2)
           ORDER BY b.created_at"#,
        owner.user_id(),
        owner.agency_id()
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn create(
    pool: &PgPool,
    owner: Owner,
    actor_user_id: i64,
    draft: &BankAccountDraft,
) -> Result<i64, ActionError> {
    let mut tx = pool.begin().await?;
    lock_owner(&mut tx, owner).await?;
    let count = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM bank_accounts
           WHERE deleted_at IS NULL AND (user_id = $1 OR agency_id = $2)"#,
        owner.user_id(),
        owner.agency_id()
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_ACCOUNTS_PER_OWNER {
        return Err(ActionError::Rule("Maksimal 5 rekening bank".into()));
    }
    let id = sqlx::query_scalar!(
        "INSERT INTO bank_accounts (user_id, agency_id, bank_code, bank_name, account_no, account_name)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        owner.user_id(),
        owner.agency_id(),
        draft.bank_code,
        draft.bank_name,
        draft.account_no,
        draft.account_name
    )
    .fetch_one(&mut *tx)
    .await?;
    record(&mut tx, "bank_account_created", id, owner, actor_user_id).await?;
    let label = format!("{} {}", draft.bank_name, mask_account_no(&draft.account_no));
    crate::notifications::notify_admins_pending(&mut tx, BANK_ENTITY, id, &label).await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn set_primary(
    pool: &PgPool,
    owner: Owner,
    actor_user_id: i64,
    bank_account_id: i64,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    lock_owner(&mut tx, owner).await?;
    let status = owned_status(&mut tx, owner, bank_account_id).await?;
    if status != VerificationStatus::Verified.code() {
        return Err(ActionError::Rule(
            "Hanya rekening yang sudah terverifikasi yang dapat dijadikan rekening utama".into(),
        ));
    }
    match owner {
        Owner::User(id) => {
            sqlx::query!(
                "UPDATE users SET primary_bank_account_id = $2 WHERE id = $1",
                id,
                bank_account_id
            )
            .execute(&mut *tx)
            .await?;
        }
        Owner::Agency(id) => {
            sqlx::query!(
                "UPDATE agencies SET primary_bank_account_id = $2 WHERE id = $1",
                id,
                bank_account_id
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    record(
        &mut tx,
        "bank_account_set_primary",
        bank_account_id,
        owner,
        actor_user_id,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn delete(
    pool: &PgPool,
    owner: Owner,
    actor_user_id: i64,
    bank_account_id: i64,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await?;
    lock_owner(&mut tx, owner).await?;
    owned_status(&mut tx, owner, bank_account_id).await?;
    let in_use = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM refunds WHERE bank_account_id = $1 AND status IN ('queued', 'processing'))
               OR EXISTS (SELECT 1 FROM payouts WHERE bank_account_id = $1 AND status IN ('queued', 'processing', 'failed'))
               AS "in_use!""#,
        bank_account_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if in_use {
        return Err(ActionError::Rule(
            "Rekening sedang dipakai untuk refund atau payout yang belum selesai".into(),
        ));
    }
    sqlx::query!(
        "UPDATE bank_accounts SET deleted_at = now() WHERE id = $1",
        bank_account_id
    )
    .execute(&mut *tx)
    .await?;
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
    record(
        &mut tx,
        "bank_account_deleted",
        bank_account_id,
        owner,
        actor_user_id,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn list_for_review(
    pool: &PgPool,
    status: Option<VerificationStatus>,
) -> Result<Vec<BankReviewRow>, DbError> {
    let status = status.map(VerificationStatus::code);
    let rows = sqlx::query_as!(
        BankReviewRow,
        r#"SELECT b.id, COALESCE(a.company_name, u.name) AS "owner_label!",
                  CASE WHEN b.agency_id IS NULL THEN 'Pengunjung' ELSE 'Agency' END AS "owner_kind!",
                  b.bank_name, b.account_no, b.account_name, b.verified_status, b.admin_note, b.created_at
           FROM bank_accounts b
           LEFT JOIN users u ON u.id = b.user_id
           LEFT JOIN agencies a ON a.id = b.agency_id
           WHERE b.deleted_at IS NULL AND ($1::text IS NULL OR b.verified_status = $1)
           ORDER BY (b.verified_status = 'unverified') DESC, b.created_at DESC"#,
        status
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

async fn lock_owner(tx: &mut Transaction<'_, Postgres>, owner: Owner) -> Result<(), ActionError> {
    let found = match owner {
        Owner::User(id) => {
            sqlx::query_scalar!("SELECT id FROM users WHERE id = $1 FOR UPDATE", id)
                .fetch_optional(&mut **tx)
                .await?
        }
        Owner::Agency(id) => {
            sqlx::query_scalar!("SELECT id FROM agencies WHERE id = $1 FOR UPDATE", id)
                .fetch_optional(&mut **tx)
                .await?
        }
    };
    found.map(|_| ()).ok_or(ActionError::NotFound)
}

async fn owned_status(
    tx: &mut Transaction<'_, Postgres>,
    owner: Owner,
    bank_account_id: i64,
) -> Result<String, ActionError> {
    sqlx::query_scalar!(
        "SELECT verified_status FROM bank_accounts
         WHERE id = $1 AND deleted_at IS NULL AND (user_id = $2 OR agency_id = $3) FOR UPDATE",
        bank_account_id,
        owner.user_id(),
        owner.agency_id()
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ActionError::NotFound)
}

async fn record(
    tx: &mut Transaction<'_, Postgres>,
    action: &str,
    bank_account_id: i64,
    owner: Owner,
    actor_user_id: i64,
) -> Result<(), sqlx::Error> {
    audit::record(
        &mut **tx,
        AuditEntry {
            action,
            entity_type: "bank_account",
            entity_id: bank_account_id,
            actor_user_id: Some(actor_user_id),
            actor_role: Some(owner.role()),
            before: None,
            after: Some(json!({ "owner": format!("{owner:?}") })),
        },
    )
    .await
}
