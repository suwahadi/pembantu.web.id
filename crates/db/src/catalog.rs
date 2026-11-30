use chrono::{DateTime, NaiveDate, Utc};
use domain::money::MoneyIdr;
use domain::worker::{Gender, PricingType};
use sqlx::PgPool;

use crate::error::DbError;

pub const PAGE_SIZE: i64 = 12;
pub const FEATURED_LIMIT: i64 = 6;

#[derive(Debug, Clone)]
pub struct CategorySummary {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub worker_count: i64,
}

#[derive(Debug, Clone)]
pub struct SkillOption {
    pub id: i64,
    pub category_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    Rating,
    Reviews,
    Experience,
    Newest,
    PriceAsc,
    PriceDesc,
}

impl SortOrder {
    pub const ALL: [SortOrder; 6] = [
        SortOrder::Rating,
        SortOrder::Reviews,
        SortOrder::Experience,
        SortOrder::Newest,
        SortOrder::PriceAsc,
        SortOrder::PriceDesc,
    ];

    pub fn code(self) -> &'static str {
        match self {
            SortOrder::Rating => "rating",
            SortOrder::Reviews => "reviews",
            SortOrder::Experience => "experience",
            SortOrder::Newest => "newest",
            SortOrder::PriceAsc => "price_asc",
            SortOrder::PriceDesc => "price_desc",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortOrder::Rating => "Rating tertinggi",
            SortOrder::Reviews => "Ulasan terbanyak",
            SortOrder::Experience => "Paling berpengalaman",
            SortOrder::Newest => "Terbaru",
            SortOrder::PriceAsc => "Harga termurah",
            SortOrder::PriceDesc => "Harga termahal",
        }
    }

    pub fn from_code(code: &str) -> Self {
        SortOrder::ALL
            .into_iter()
            .find(|sort| sort.code() == code)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct WorkerSearch {
    pub category_slug: Option<String>,
    pub location_slug: Option<String>,
    pub min_rating: Option<f64>,
    pub keyword: Option<String>,
    pub sort: SortOrder,
    pub page: i64,
}

#[derive(Debug, Clone)]
pub struct WorkerCard {
    pub public_id: String,
    pub name: String,
    pub photo_path: Option<String>,
    pub category_name: String,
    pub city: Option<String>,
    pub agency_name: String,
    pub rating: f64,
    pub total_reviews: i32,
    pub experience_years: i32,
    pub min_price_idr: i64,
    pub bio: Option<String>,
}

impl WorkerCard {
    pub fn bio_excerpt(&self) -> Option<String> {
        self.bio
            .as_deref()
            .map(|bio| domain::worker::excerpt(bio, domain::worker::EXCERPT_MAX_CHARS))
            .filter(|text| !text.is_empty())
    }

    pub fn min_price(&self) -> MoneyIdr {
        MoneyIdr::new(self.min_price_idr).unwrap_or_default()
    }

    pub fn initial(&self) -> String {
        domain::worker::name_initials(&self.name)
    }

    pub fn rating_text(&self) -> String {
        format!("{:.1}", self.rating)
    }
}

#[derive(Debug, Clone)]
pub struct SearchPage {
    pub items: Vec<WorkerCard>,
    pub total: i64,
    pub page: i64,
}

impl SearchPage {
    pub fn total_pages(&self) -> i64 {
        ((self.total + PAGE_SIZE - 1) / PAGE_SIZE).max(1)
    }

    pub fn has_previous(&self) -> bool {
        self.page > 1
    }

    pub fn has_next(&self) -> bool {
        self.page < self.total_pages()
    }
}

#[derive(Debug, Clone)]
pub struct ProfileSkill {
    pub name: String,
    pub is_primary: bool,
}

#[derive(Debug, Clone)]
pub struct ProfilePricing {
    pub pricing_type: PricingType,
    pub price: MoneyIdr,
    pub min_order: MoneyIdr,
    pub min_duration: Option<i32>,
    pub max_duration: Option<i32>,
    pub description: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct ProfileArea {
    pub city: String,
    pub radius_km: i32,
    pub additional_fee: MoneyIdr,
    pub is_primary: bool,
}

#[derive(Debug, Clone)]
pub struct WorkerProfile {
    pub id: i64,
    pub public_id: String,
    pub name: String,
    pub gender: Option<Gender>,
    pub birth_date: Option<NaiveDate>,
    pub photo_path: Option<String>,
    pub bio: Option<String>,
    pub experience_years: i32,
    pub rating: f64,
    pub total_reviews: i32,
    pub total_completed_orders: i32,
    pub category_name: String,
    pub agency_name: String,
    pub city: Option<String>,
    pub is_available: bool,
    pub is_active: bool,
    pub verification_status: String,
    pub rejection_reason: Option<String>,
    pub skills: Vec<ProfileSkill>,
    pub pricings: Vec<ProfilePricing>,
    pub areas: Vec<ProfileArea>,
}

impl WorkerProfile {
    pub fn initial(&self) -> String {
        domain::worker::name_initials(&self.name)
    }

    pub fn rating_text(&self) -> String {
        format!("{:.1}", self.rating)
    }

    pub fn status_label(&self) -> &'static str {
        crate::reviews::verification_label(&self.verification_status)
    }

    pub fn gender_label(&self) -> Option<&'static str> {
        self.gender.map(Gender::label)
    }

    pub fn age_on(&self, today: NaiveDate) -> Option<i32> {
        self.birth_date
            .and_then(|birth| today.years_since(birth))
            .and_then(|years| i32::try_from(years).ok())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    PublicOnly,
    Any,
}

pub async fn active_categories(pool: &PgPool) -> Result<Vec<CategorySummary>, DbError> {
    let rows = sqlx::query_as!(
        CategorySummary,
        r#"SELECT c.id, c.name, c.slug, c.description, c.icon,
                  (SELECT count(*) FROM workers w JOIN agencies a ON a.id = w.agency_id
                   WHERE w.category_id = c.id AND w.is_active AND w.is_available
                     AND w.verification_status = 'verified' AND a.verification_status = 'verified') AS "worker_count!"
           FROM service_categories c
           WHERE c.is_active ORDER BY c.sort_order, c.name"#
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn active_skills(pool: &PgPool) -> Result<Vec<SkillOption>, DbError> {
    let rows = sqlx::query_as!(
        SkillOption,
        "SELECT id, category_id, name FROM service_skills WHERE is_active ORDER BY category_id, sort_order, name"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn search_workers(pool: &PgPool, search: &WorkerSearch) -> Result<SearchPage, DbError> {
    let page = search.page.max(1);
    let offset = (page - 1) * PAGE_SIZE;
    let keyword = search
        .keyword
        .as_deref()
        .map(|value| format!("%{}%", escape_like(value)));
    let rows = sqlx::query!(
        r#"SELECT w.public_id, w.name, w.photo_path, c.name AS category_name, l.city AS "city?",
                  a.company_name AS agency_name, w.rating::float8 AS "rating!", w.total_reviews,
                  w.experience_years, w.min_price_idr, w.bio, count(*) OVER () AS "total!"
           FROM workers w
           JOIN agencies a ON a.id = w.agency_id
           JOIN service_categories c ON c.id = w.category_id
           LEFT JOIN locations l ON l.id = w.location_id
           WHERE w.is_active AND w.is_available AND w.verification_status = 'verified'
             AND a.verification_status = 'verified' AND c.is_active
             AND ($1::text IS NULL OR c.slug = $1)
             AND ($2::text IS NULL OR EXISTS (
                   SELECT 1 FROM worker_service_areas wa JOIN locations al ON al.id = wa.location_id
                   WHERE wa.worker_id = w.id AND wa.is_active AND al.slug = $2))
             AND ($3::float8 IS NULL OR w.rating::float8 >= $3)
             AND ($4::text IS NULL OR w.name ILIKE $4 OR w.bio ILIKE $4)
           ORDER BY
             CASE WHEN $5 = 'rating' THEN w.rating END DESC NULLS LAST,
             CASE WHEN $5 = 'reviews' THEN w.total_reviews END DESC NULLS LAST,
             CASE WHEN $5 = 'experience' THEN w.experience_years END DESC NULLS LAST,
             CASE WHEN $5 = 'price_asc' THEN w.min_price_idr END ASC NULLS LAST,
             CASE WHEN $5 = 'price_desc' THEN w.min_price_idr END DESC NULLS LAST,
             w.created_at DESC, w.id DESC
           LIMIT $6 OFFSET $7"#,
        search.category_slug,
        search.location_slug,
        search.min_rating,
        keyword,
        search.sort.code(),
        PAGE_SIZE,
        offset
    )
    .fetch_all(pool)
    .await?;
    let total = rows.first().map_or(0, |row| row.total);
    let items = rows
        .into_iter()
        .map(|row| WorkerCard {
            public_id: row.public_id,
            name: row.name,
            photo_path: row.photo_path,
            category_name: row.category_name,
            city: row.city,
            agency_name: row.agency_name,
            rating: row.rating,
            total_reviews: row.total_reviews,
            experience_years: row.experience_years,
            min_price_idr: row.min_price_idr,
            bio: row.bio,
        })
        .collect();
    Ok(SearchPage { items, total, page })
}

pub async fn featured_workers(pool: &PgPool) -> Result<Vec<WorkerCard>, DbError> {
    let search = WorkerSearch {
        page: 1,
        ..WorkerSearch::default()
    };
    let mut page = search_workers(pool, &search).await?;
    page.items
        .truncate(usize::try_from(FEATURED_LIMIT).unwrap_or(usize::MAX));
    Ok(page.items)
}

pub async fn find_worker_profile(
    pool: &PgPool,
    public_id: &str,
    visibility: Visibility,
) -> Result<Option<WorkerProfile>, DbError> {
    let public_only = visibility == Visibility::PublicOnly;
    let Some(row) = sqlx::query!(
        r#"SELECT w.id, w.public_id, w.name, w.gender, w.birth_date, w.photo_path, w.bio,
                  w.experience_years, w.rating::float8 AS "rating!", w.total_reviews,
                  w.total_completed_orders, c.name AS category_name, a.company_name AS agency_name,
                  l.city AS "city?", w.is_available, w.is_active, w.verification_status, w.rejection_reason
           FROM workers w
           JOIN agencies a ON a.id = w.agency_id
           JOIN service_categories c ON c.id = w.category_id
           LEFT JOIN locations l ON l.id = w.location_id
           WHERE w.public_id = $1
             AND (NOT $2 OR (w.is_active AND w.is_available AND w.verification_status = 'verified'
                             AND a.verification_status = 'verified'))"#,
        public_id,
        public_only
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(None);
    };
    let gender = row
        .gender
        .as_deref()
        .and_then(|code| code.parse::<Gender>().ok());
    Ok(Some(WorkerProfile {
        id: row.id,
        public_id: row.public_id,
        name: row.name,
        gender,
        birth_date: row.birth_date,
        photo_path: row.photo_path,
        bio: row.bio,
        experience_years: row.experience_years,
        rating: row.rating,
        total_reviews: row.total_reviews,
        total_completed_orders: row.total_completed_orders,
        category_name: row.category_name,
        agency_name: row.agency_name,
        city: row.city,
        is_available: row.is_available,
        is_active: row.is_active,
        verification_status: row.verification_status,
        rejection_reason: row.rejection_reason,
        skills: profile_skills(pool, row.id).await?,
        pricings: profile_pricings(pool, row.id).await?,
        areas: profile_areas(pool, row.id).await?,
    }))
}

async fn profile_skills(pool: &PgPool, worker_id: i64) -> Result<Vec<ProfileSkill>, DbError> {
    let rows = sqlx::query_as!(
        ProfileSkill,
        "SELECT s.name, ws.is_primary FROM worker_skills ws JOIN service_skills s ON s.id = ws.skill_id
         WHERE ws.worker_id = $1 ORDER BY ws.is_primary DESC, ws.sort_order, s.name",
        worker_id
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

async fn profile_pricings(pool: &PgPool, worker_id: i64) -> Result<Vec<ProfilePricing>, DbError> {
    let rows = sqlx::query!(
        "SELECT pricing_type, price_idr, min_order_amount_idr, min_duration, max_duration, description, is_default
         FROM worker_service_pricings WHERE worker_id = $1 AND is_active
         ORDER BY is_default DESC, sort_order, price_idr",
        worker_id
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(ProfilePricing {
                pricing_type: row
                    .pricing_type
                    .parse::<PricingType>()
                    .map_err(|error| DbError::InvalidData(error.to_string()))?,
                price: money(row.price_idr)?,
                min_order: money(row.min_order_amount_idr)?,
                min_duration: row.min_duration,
                max_duration: row.max_duration,
                description: row.description,
                is_default: row.is_default,
            })
        })
        .collect()
}

async fn profile_areas(pool: &PgPool, worker_id: i64) -> Result<Vec<ProfileArea>, DbError> {
    let rows = sqlx::query!(
        "SELECT l.city, wa.radius_km, wa.additional_fee_idr, wa.is_primary
         FROM worker_service_areas wa JOIN locations l ON l.id = wa.location_id
         WHERE wa.worker_id = $1 AND wa.is_active ORDER BY wa.is_primary DESC, l.city",
        worker_id
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(ProfileArea {
                city: row.city,
                radius_km: row.radius_km,
                additional_fee: money(row.additional_fee_idr)?,
                is_primary: row.is_primary,
            })
        })
        .collect()
}

pub(crate) fn money(amount: i64) -> Result<MoneyIdr, DbError> {
    MoneyIdr::new(amount).map_err(|error| DbError::InvalidData(error.to_string()))
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

#[derive(Debug, Clone)]
pub struct SitemapWorker {
    pub public_id: String,
    pub updated_at: DateTime<Utc>,
}

pub async fn sitemap_workers(pool: &PgPool) -> Result<Vec<SitemapWorker>, DbError> {
    let rows = sqlx::query_as!(
        SitemapWorker,
        "SELECT w.public_id, w.updated_at FROM workers w
         JOIN agencies a ON a.id = w.agency_id
         JOIN service_categories c ON c.id = w.category_id
         WHERE w.is_active AND w.is_available AND w.verification_status = 'verified'
           AND a.verification_status = 'verified' AND c.is_active
         ORDER BY w.updated_at DESC"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
