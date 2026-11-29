use chrono::{DateTime, NaiveDate, Utc};
use domain::role::Role;
use sqlx::{PgConnection, PgPool};

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("database tujuan harus kosong, tabel {0} sudah berisi data")]
    TargetNotEmpty(String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timestamps {
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct LocationRecord {
    pub id: i64,
    pub city: String,
    pub slug: String,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone)]
pub struct CategoryRecord {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i32,
    pub is_active: bool,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone)]
pub struct SkillRecord {
    pub id: i64,
    pub category_id: i64,
    pub name: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone)]
pub struct UserRecord {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub password_hash: String,
    pub address: Option<String>,
    pub status: String,
    pub roles: Vec<Role>,
    pub onboarded_at: Option<DateTime<Utc>>,
    pub last_login_at: Option<DateTime<Utc>>,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone)]
pub struct AgencyRecord {
    pub id: i64,
    pub user_id: i64,
    pub company_name: String,
    pub description: Option<String>,
    pub business_license_no: Option<String>,
    pub tax_id: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub location_id: Option<i64>,
    pub verification_status: String,
    pub verified_at: Option<DateTime<Utc>>,
    pub rejection_reason: Option<String>,
    pub rating_avg: Option<String>,
    pub orders_completed_count: i32,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BankOwner {
    User(i64),
    Agency(i64),
}

#[derive(Debug, Clone)]
pub struct BankAccountRecord {
    pub id: i64,
    pub owner: BankOwner,
    pub bank_code: String,
    pub bank_name: String,
    pub account_no: String,
    pub account_name: String,
    pub verified_status: String,
    pub verified_at: Option<DateTime<Utc>>,
    pub admin_note: Option<String>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimaryBankLink {
    pub owner: BankOwner,
    pub bank_account_id: i64,
}

#[derive(Debug, Clone)]
pub struct WorkerRecord {
    pub id: i64,
    pub public_id: String,
    pub agency_id: i64,
    pub category_id: i64,
    pub location_id: Option<i64>,
    pub name: String,
    pub gender: Option<String>,
    pub birth_date: Option<NaiveDate>,
    pub photo_path: Option<String>,
    pub bio: Option<String>,
    pub experience_years: i32,
    pub is_available: bool,
    pub is_active: bool,
    pub verification_status: String,
    pub verified_at: Option<DateTime<Utc>>,
    pub rejection_reason: Option<String>,
    pub rating: String,
    pub total_reviews: i32,
    pub total_completed_orders: i32,
    pub min_price_idr: i64,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone)]
pub struct WorkerSkillRecord {
    pub worker_id: i64,
    pub skill_id: i64,
    pub is_primary: bool,
    pub sort_order: i32,
    pub proficiency_level: String,
    pub experience_years: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PricingRecord {
    pub id: i64,
    pub worker_id: i64,
    pub pricing_type: String,
    pub price_idr: i64,
    pub min_order_amount_idr: i64,
    pub min_duration: Option<i32>,
    pub max_duration: Option<i32>,
    pub description: Option<String>,
    pub is_default: bool,
    pub sort_order: i32,
    pub is_active: bool,
    pub effective_date: Option<NaiveDate>,
    pub expiry_date: Option<NaiveDate>,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone)]
pub struct AreaRecord {
    pub id: i64,
    pub worker_id: i64,
    pub location_id: i64,
    pub is_primary: bool,
    pub radius_km: i32,
    pub additional_fee_idr: i64,
    pub notes: Option<String>,
    pub is_active: bool,
    pub stamps: Timestamps,
}

#[derive(Debug, Clone, Default)]
pub struct ImportBatch {
    pub locations: Vec<LocationRecord>,
    pub categories: Vec<CategoryRecord>,
    pub skills: Vec<SkillRecord>,
    pub users: Vec<UserRecord>,
    pub agencies: Vec<AgencyRecord>,
    pub bank_accounts: Vec<BankAccountRecord>,
    pub primary_banks: Vec<PrimaryBankLink>,
    pub workers: Vec<WorkerRecord>,
    pub worker_skills: Vec<WorkerSkillRecord>,
    pub pricings: Vec<PricingRecord>,
    pub areas: Vec<AreaRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableCount {
    pub table: &'static str,
    pub rows: i64,
}

impl TableCount {
    fn new(table: &'static str, rows: i64) -> Self {
        Self { table, rows }
    }
}

pub async fn ensure_empty(pool: &PgPool) -> Result<(), ImportError> {
    let mut conn = pool.acquire().await?;
    ensure_empty_on(&mut conn).await
}

async fn ensure_empty_on(conn: &mut PgConnection) -> Result<(), ImportError> {
    let occupied = sqlx::query_scalar!(
        "SELECT CASE
             WHEN EXISTS (SELECT 1 FROM users) THEN 'users'
             WHEN EXISTS (SELECT 1 FROM agencies) THEN 'agencies'
             WHEN EXISTS (SELECT 1 FROM bank_accounts) THEN 'bank_accounts'
             WHEN EXISTS (SELECT 1 FROM workers) THEN 'workers'
             WHEN EXISTS (SELECT 1 FROM service_categories) THEN 'service_categories'
             WHEN EXISTS (SELECT 1 FROM locations) THEN 'locations'
         END AS occupied"
    )
    .fetch_one(&mut *conn)
    .await?;
    match occupied.as_deref() {
        Some(table) => Err(ImportError::TargetNotEmpty(table.to_owned())),
        None => Ok(()),
    }
}

pub async fn write(pool: &PgPool, batch: &ImportBatch) -> Result<(), ImportError> {
    let mut tx = pool.begin().await?;
    ensure_empty_on(&mut tx).await?;
    insert_roles(&mut tx).await?;
    insert_master_data(&mut tx, batch).await?;
    insert_accounts(&mut tx, batch).await?;
    insert_workers(&mut tx, batch).await?;
    sync_identities(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn table_counts(pool: &PgPool) -> Result<Vec<TableCount>, ImportError> {
    let row = sqlx::query!(
        r#"SELECT
             (SELECT count(*) FROM locations) AS "locations!",
             (SELECT count(*) FROM service_categories) AS "service_categories!",
             (SELECT count(*) FROM service_skills) AS "service_skills!",
             (SELECT count(*) FROM users) AS "users!",
             (SELECT count(*) FROM user_roles) AS "user_roles!",
             (SELECT count(*) FROM agencies) AS "agencies!",
             (SELECT count(*) FROM bank_accounts) AS "bank_accounts!",
             (SELECT count(*) FROM workers) AS "workers!",
             (SELECT count(*) FROM worker_skills) AS "worker_skills!",
             (SELECT count(*) FROM worker_service_pricings) AS "worker_service_pricings!",
             (SELECT count(*) FROM worker_service_areas) AS "worker_service_areas!""#
    )
    .fetch_one(pool)
    .await?;
    Ok(vec![
        TableCount::new("locations", row.locations),
        TableCount::new("service_categories", row.service_categories),
        TableCount::new("service_skills", row.service_skills),
        TableCount::new("users", row.users),
        TableCount::new("user_roles", row.user_roles),
        TableCount::new("agencies", row.agencies),
        TableCount::new("bank_accounts", row.bank_accounts),
        TableCount::new("workers", row.workers),
        TableCount::new("worker_skills", row.worker_skills),
        TableCount::new("worker_service_pricings", row.worker_service_pricings),
        TableCount::new("worker_service_areas", row.worker_service_areas),
    ])
}

async fn insert_roles(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    for role in Role::ALL {
        sqlx::query!(
            "INSERT INTO roles (code, label) VALUES ($1, $2) ON CONFLICT (code) DO NOTHING",
            role.code(),
            role.label()
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn insert_master_data(
    conn: &mut PgConnection,
    batch: &ImportBatch,
) -> Result<(), sqlx::Error> {
    for location in &batch.locations {
        sqlx::query!(
            "INSERT INTO locations (id, city, slug, created_at, updated_at)
             OVERRIDING SYSTEM VALUE VALUES ($1, $2, $3, $4, $5)",
            location.id,
            location.city,
            location.slug,
            location.stamps.created_at,
            location.stamps.updated_at
        )
        .execute(&mut *conn)
        .await?;
    }
    for category in &batch.categories {
        insert_category(conn, category).await?;
    }
    for skill in &batch.skills {
        sqlx::query!(
            "INSERT INTO service_skills (id, category_id, name, sort_order, is_active, created_at, updated_at)
             OVERRIDING SYSTEM VALUE VALUES ($1, $2, $3, $4, $5, $6, $7)",
            skill.id,
            skill.category_id,
            skill.name,
            skill.sort_order,
            skill.is_active,
            skill.stamps.created_at,
            skill.stamps.updated_at
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn insert_category(
    conn: &mut PgConnection,
    category: &CategoryRecord,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO service_categories (id, code, name, slug, description, icon, sort_order, is_active,
                                         created_at, updated_at)
         OVERRIDING SYSTEM VALUE VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        category.id,
        category.code,
        category.name,
        category.slug,
        category.description,
        category.icon,
        category.sort_order,
        category.is_active,
        category.stamps.created_at,
        category.stamps.updated_at
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_accounts(conn: &mut PgConnection, batch: &ImportBatch) -> Result<(), sqlx::Error> {
    for user in &batch.users {
        insert_user(conn, user).await?;
    }
    for agency in &batch.agencies {
        insert_agency(conn, agency).await?;
    }
    for account in &batch.bank_accounts {
        insert_bank_account(conn, account).await?;
    }
    for link in &batch.primary_banks {
        link_primary_bank(conn, *link).await?;
    }
    Ok(())
}

async fn insert_user(conn: &mut PgConnection, user: &UserRecord) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO users (id, name, email, phone, password_hash, address, status, onboarded_at,
                            last_login_at, created_at, updated_at)
         OVERRIDING SYSTEM VALUE VALUES ($1, $2, $3::text, $4, $5, $6, $7, $8, $9, $10, $11)",
        user.id,
        user.name,
        user.email,
        user.phone,
        user.password_hash,
        user.address,
        user.status,
        user.onboarded_at,
        user.last_login_at,
        user.stamps.created_at,
        user.stamps.updated_at
    )
    .execute(&mut *conn)
    .await?;
    for role in &user.roles {
        sqlx::query!(
            "INSERT INTO user_roles (user_id, role_id, created_at)
             SELECT $1, id, $3 FROM roles WHERE code = $2",
            user.id,
            role.code(),
            user.stamps.created_at
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn insert_agency(conn: &mut PgConnection, agency: &AgencyRecord) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO agencies (id, user_id, company_name, description, business_license_no, tax_id, phone,
                               address, location_id, verification_status, verified_at, rejection_reason,
                               rating_avg, orders_completed_count, created_at, updated_at)
         OVERRIDING SYSTEM VALUE
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13::text::numeric, $14, $15, $16)",
        agency.id,
        agency.user_id,
        agency.company_name,
        agency.description,
        agency.business_license_no,
        agency.tax_id,
        agency.phone,
        agency.address,
        agency.location_id,
        agency.verification_status,
        agency.verified_at,
        agency.rejection_reason,
        agency.rating_avg,
        agency.orders_completed_count,
        agency.stamps.created_at,
        agency.stamps.updated_at
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn owner_ids(owner: BankOwner) -> (Option<i64>, Option<i64>) {
    match owner {
        BankOwner::User(id) => (Some(id), None),
        BankOwner::Agency(id) => (None, Some(id)),
    }
}

async fn insert_bank_account(
    conn: &mut PgConnection,
    account: &BankAccountRecord,
) -> Result<(), sqlx::Error> {
    let (user_id, agency_id) = owner_ids(account.owner);
    sqlx::query!(
        "INSERT INTO bank_accounts (id, user_id, agency_id, bank_code, bank_name, account_no, account_name,
                                    verified_status, verified_at, admin_note, deleted_at, created_at, updated_at)
         OVERRIDING SYSTEM VALUE VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        account.id,
        user_id,
        agency_id,
        account.bank_code,
        account.bank_name,
        account.account_no,
        account.account_name,
        account.verified_status,
        account.verified_at,
        account.admin_note,
        account.deleted_at,
        account.stamps.created_at,
        account.stamps.updated_at
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn link_primary_bank(
    conn: &mut PgConnection,
    link: PrimaryBankLink,
) -> Result<(), sqlx::Error> {
    match link.owner {
        BankOwner::User(id) => {
            sqlx::query!(
                "UPDATE users SET primary_bank_account_id = $2 WHERE id = $1",
                id,
                link.bank_account_id
            )
            .execute(&mut *conn)
            .await?;
        }
        BankOwner::Agency(id) => {
            sqlx::query!(
                "UPDATE agencies SET primary_bank_account_id = $2 WHERE id = $1",
                id,
                link.bank_account_id
            )
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

async fn insert_workers(conn: &mut PgConnection, batch: &ImportBatch) -> Result<(), sqlx::Error> {
    for worker in &batch.workers {
        insert_worker(conn, worker).await?;
    }
    for skill in &batch.worker_skills {
        sqlx::query!(
            "INSERT INTO worker_skills (worker_id, skill_id, is_primary, sort_order, proficiency_level,
                                        experience_years, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
            skill.worker_id,
            skill.skill_id,
            skill.is_primary,
            skill.sort_order,
            skill.proficiency_level,
            skill.experience_years,
            skill.created_at
        )
        .execute(&mut *conn)
        .await?;
    }
    for pricing in &batch.pricings {
        insert_pricing(conn, pricing).await?;
    }
    for area in &batch.areas {
        insert_area(conn, area).await?;
    }
    Ok(())
}

async fn insert_worker(conn: &mut PgConnection, worker: &WorkerRecord) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO workers (id, public_id, agency_id, category_id, location_id, name, gender, birth_date,
                              photo_path, bio, experience_years, is_available, is_active, verification_status,
                              verified_at, rejection_reason, rating, total_reviews, total_completed_orders,
                              min_price_idr, created_at, updated_at)
         OVERRIDING SYSTEM VALUE
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17::text::numeric,
                 $18, $19, $20, $21, $22)",
        worker.id,
        worker.public_id,
        worker.agency_id,
        worker.category_id,
        worker.location_id,
        worker.name,
        worker.gender,
        worker.birth_date,
        worker.photo_path,
        worker.bio,
        worker.experience_years,
        worker.is_available,
        worker.is_active,
        worker.verification_status,
        worker.verified_at,
        worker.rejection_reason,
        worker.rating,
        worker.total_reviews,
        worker.total_completed_orders,
        worker.min_price_idr,
        worker.stamps.created_at,
        worker.stamps.updated_at
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_pricing(
    conn: &mut PgConnection,
    pricing: &PricingRecord,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO worker_service_pricings (id, worker_id, pricing_type, price_idr, min_order_amount_idr,
                                              min_duration, max_duration, description, is_default, sort_order,
                                              is_active, effective_date, expiry_date, created_at, updated_at)
         OVERRIDING SYSTEM VALUE
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        pricing.id,
        pricing.worker_id,
        pricing.pricing_type,
        pricing.price_idr,
        pricing.min_order_amount_idr,
        pricing.min_duration,
        pricing.max_duration,
        pricing.description,
        pricing.is_default,
        pricing.sort_order,
        pricing.is_active,
        pricing.effective_date,
        pricing.expiry_date,
        pricing.stamps.created_at,
        pricing.stamps.updated_at
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_area(conn: &mut PgConnection, area: &AreaRecord) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO worker_service_areas (id, worker_id, location_id, is_primary, radius_km, additional_fee_idr,
                                           notes, is_active, created_at, updated_at)
         OVERRIDING SYSTEM VALUE VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        area.id,
        area.worker_id,
        area.location_id,
        area.is_primary,
        area.radius_km,
        area.additional_fee_idr,
        area.notes,
        area.is_active,
        area.stamps.created_at,
        area.stamps.updated_at
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn sync_identities(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(
        "SELECT
             setval(pg_get_serial_sequence('locations', 'id'), COALESCE((SELECT max(id) FROM locations), 0) + 1, false),
             setval(pg_get_serial_sequence('service_categories', 'id'), COALESCE((SELECT max(id) FROM service_categories), 0) + 1, false),
             setval(pg_get_serial_sequence('service_skills', 'id'), COALESCE((SELECT max(id) FROM service_skills), 0) + 1, false),
             setval(pg_get_serial_sequence('users', 'id'), COALESCE((SELECT max(id) FROM users), 0) + 1, false),
             setval(pg_get_serial_sequence('agencies', 'id'), COALESCE((SELECT max(id) FROM agencies), 0) + 1, false),
             setval(pg_get_serial_sequence('bank_accounts', 'id'), COALESCE((SELECT max(id) FROM bank_accounts), 0) + 1, false),
             setval(pg_get_serial_sequence('workers', 'id'), COALESCE((SELECT max(id) FROM workers), 0) + 1, false),
             setval(pg_get_serial_sequence('worker_service_pricings', 'id'), COALESCE((SELECT max(id) FROM worker_service_pricings), 0) + 1, false),
             setval(pg_get_serial_sequence('worker_service_areas', 'id'), COALESCE((SELECT max(id) FROM worker_service_areas), 0) + 1, false)",
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
