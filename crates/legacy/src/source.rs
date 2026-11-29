use chrono::{NaiveDate, NaiveDateTime};
use sqlx::{FromRow, PgConnection};

#[derive(Debug, Clone, FromRow)]
pub struct LegacyLocation {
    pub id: i64,
    pub city: String,
    pub slug: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyCategory {
    pub id: i64,
    pub code: Option<String>,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacySkill {
    pub id: i64,
    pub category_id: i64,
    pub name: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyUser {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub password: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub status: String,
    pub primary_bank_account_id: Option<i64>,
    pub last_login_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyUserRole {
    pub user_id: i64,
    pub role_name: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyAgency {
    pub id: i64,
    pub user_id: i64,
    pub company_name: String,
    pub description: Option<String>,
    pub business_license_no: Option<String>,
    pub tax_id: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub location_id: Option<i64>,
    pub primary_bank_account_id: Option<i64>,
    pub verification_status: String,
    pub verified_at: Option<NaiveDateTime>,
    pub rejection_reason: Option<String>,
    pub rating_avg: Option<String>,
    pub orders_completed_count: i32,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyBankAccount {
    pub id: i64,
    pub owner_type: String,
    pub owner_id: i64,
    pub bank_code: String,
    pub bank_name: String,
    pub account_no: String,
    pub account_name: String,
    pub verified_status: String,
    pub verified_at: Option<NaiveDateTime>,
    pub admin_note: Option<String>,
    pub is_primary: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyWorker {
    pub id: i64,
    pub public_id: Option<String>,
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
    pub availability_status: String,
    pub is_active: bool,
    pub verification_status: String,
    pub verified_at: Option<NaiveDateTime>,
    pub rejection_reason: Option<String>,
    pub rating: String,
    pub total_reviews: i32,
    pub total_completed_orders: i32,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyWorkerSkill {
    pub worker_id: i64,
    pub skill_id: i64,
    pub proficiency_level: String,
    pub experience_years: i32,
    pub is_primary: bool,
    pub sort_order: i32,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyPricing {
    pub id: i64,
    pub worker_id: i64,
    pub pricing_type: String,
    pub price_idr: i64,
    pub min_duration: Option<i32>,
    pub max_duration: Option<i32>,
    pub description: Option<String>,
    pub is_active: bool,
    pub is_default: bool,
    pub sort_order: i32,
    pub min_order_amount: i64,
    pub effective_date: Option<NaiveDate>,
    pub expiry_date: Option<NaiveDate>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
pub struct LegacyArea {
    pub id: i64,
    pub worker_id: i64,
    pub location_id: i64,
    pub radius_km: i32,
    pub is_primary: bool,
    pub additional_fee_idr: i64,
    pub notes: Option<String>,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub locations: Vec<LegacyLocation>,
    pub categories: Vec<LegacyCategory>,
    pub skills: Vec<LegacySkill>,
    pub users: Vec<LegacyUser>,
    pub user_roles: Vec<LegacyUserRole>,
    pub agencies: Vec<LegacyAgency>,
    pub bank_accounts: Vec<LegacyBankAccount>,
    pub workers: Vec<LegacyWorker>,
    pub worker_skills: Vec<LegacyWorkerSkill>,
    pub pricings: Vec<LegacyPricing>,
    pub areas: Vec<LegacyArea>,
}

const LOCATIONS_SQL: &str =
    "SELECT id, city, slug, created_at, updated_at FROM locations ORDER BY id";

const CATEGORIES_SQL: &str =
    "SELECT id, code, name, slug, description, icon, sort_order, is_active,
        created_at, updated_at FROM service_categories ORDER BY id";

const SKILLS_SQL: &str =
    "SELECT id, category_id, name, sort_order, is_active, created_at, updated_at
        FROM service_skills ORDER BY id";

const USERS_SQL: &str =
    "SELECT id, name, email, password, phone, address, status, primary_bank_account_id,
        last_login_at, created_at, updated_at, deleted_at FROM users ORDER BY id";

const USER_ROLES_SQL: &str = "SELECT ur.user_id, r.name AS role_name
        FROM user_roles ur JOIN roles r ON r.id = ur.role_id ORDER BY ur.user_id, r.id";

const AGENCIES_SQL: &str = "SELECT id, user_id, company_name, description, business_license_no, tax_id, phone,
        address, location_id, primary_bank_account_id, verification_status, verified_at, rejection_reason,
        rating_avg::text AS rating_avg, orders_completed_count, created_at, updated_at, deleted_at
        FROM agencies ORDER BY id";

const BANK_ACCOUNTS_SQL: &str = "SELECT id, owner_type, owner_id, bank_code, bank_name, account_no,
        account_name, verified_status, verified_at, admin_note, is_primary, created_at, updated_at, deleted_at
        FROM bank_accounts ORDER BY id";

const WORKERS_SQL: &str = "SELECT id, public_id, agency_id, category_id, location_id, name, gender,
        birth_date, photo_path, bio, experience_years, is_available, availability_status, is_active,
        verification_status, verified_at, rejection_reason, rating::text AS rating, total_reviews,
        total_completed_orders, created_at, updated_at, deleted_at FROM workers ORDER BY id";

const WORKER_SKILLS_SQL: &str =
    "SELECT worker_id, skill_id, proficiency_level, experience_years, is_primary,
        sort_order, created_at FROM worker_skills ORDER BY id";

const PRICINGS_SQL: &str = "SELECT id, worker_id, pricing_type, price_idr, min_duration, max_duration,
        description, is_active, is_default, sort_order, min_order_amount, effective_date, expiry_date,
        created_at, updated_at FROM worker_service_pricings ORDER BY id";

const AREAS_SQL: &str =
    "SELECT id, worker_id, location_id, radius_km, is_primary, additional_fee_idr, notes,
        is_active, created_at, updated_at FROM worker_service_areas ORDER BY id";

pub async fn load(conn: &mut PgConnection) -> Result<Snapshot, sqlx::Error> {
    Ok(Snapshot {
        locations: fetch(&mut *conn, LOCATIONS_SQL).await?,
        categories: fetch(&mut *conn, CATEGORIES_SQL).await?,
        skills: fetch(&mut *conn, SKILLS_SQL).await?,
        users: fetch(&mut *conn, USERS_SQL).await?,
        user_roles: fetch(&mut *conn, USER_ROLES_SQL).await?,
        agencies: fetch(&mut *conn, AGENCIES_SQL).await?,
        bank_accounts: fetch(&mut *conn, BANK_ACCOUNTS_SQL).await?,
        workers: fetch(&mut *conn, WORKERS_SQL).await?,
        worker_skills: fetch(&mut *conn, WORKER_SKILLS_SQL).await?,
        pricings: fetch(&mut *conn, PRICINGS_SQL).await?,
        areas: fetch(&mut *conn, AREAS_SQL).await?,
    })
}

async fn fetch<T>(conn: &mut PgConnection, sql: &'static str) -> Result<Vec<T>, sqlx::Error>
where
    T: for<'r> FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
{
    sqlx::query_as::<_, T>(sql).fetch_all(conn).await
}
