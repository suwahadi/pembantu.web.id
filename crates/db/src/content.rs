use chrono::{DateTime, Utc};
use domain::content::{FaqDraft, PageDraft, TestimonialDraft, page_path, stars};
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use crate::audit::{self, AuditEntry};
use crate::error::{ActionError, DbError};

const ADMIN_ROLE: &str = "admin";
const SYSTEM_PAGE_RULE: &str = "Halaman wajib tidak bisa dihapus.";
const SLUG_TAKEN_RULE: &str = "Slug sudah dipakai halaman lain.";
const PAGES_SLUG_CONSTRAINT: &str = "pages_slug_key";

#[derive(Debug, Clone)]
pub struct PageRow {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub body_markdown: String,
    pub body_html: String,
    pub meta_description: Option<String>,
    pub is_system: bool,
    pub is_published: bool,
    pub show_in_footer: bool,
    pub sort_order: i32,
    pub updated_at: DateTime<Utc>,
}

impl PageRow {
    pub fn path(&self) -> String {
        page_path(&self.slug)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FooterLink {
    pub title: String,
    pub href: String,
}

#[derive(Debug, Clone)]
pub struct SystemPageSeed {
    pub slug: &'static str,
    pub title: &'static str,
    pub body_markdown: &'static str,
    pub body_html: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone)]
pub struct FaqRow {
    pub id: i64,
    pub question: String,
    pub answer_markdown: String,
    pub answer_html: String,
    pub sort_order: i32,
    pub is_published: bool,
}

#[derive(Debug, Clone)]
pub struct FaqSeed {
    pub question: &'static str,
    pub answer_markdown: &'static str,
    pub answer_html: String,
}

#[derive(Debug, Clone)]
pub struct TestimonialRow {
    pub id: i64,
    pub author_name: String,
    pub author_role: Option<String>,
    pub city: Option<String>,
    pub rating: i16,
    pub quote: String,
    pub photo_path: Option<String>,
    pub is_featured: bool,
    pub is_published: bool,
    pub sort_order: i32,
}

impl TestimonialRow {
    pub fn filled_stars(&self) -> usize {
        stars(self.rating).0
    }

    pub fn empty_stars(&self) -> usize {
        stars(self.rating).1
    }

    pub fn initial(&self) -> String {
        domain::worker::name_initials(&self.author_name)
    }

    pub fn byline(&self) -> String {
        [self.author_role.as_deref(), self.city.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    PublishedOnly,
    All,
}

impl Visibility {
    fn published_only(self) -> bool {
        self == Visibility::PublishedOnly
    }
}

pub async fn ensure_system_pages(pool: &PgPool, seeds: &[SystemPageSeed]) -> Result<(), DbError> {
    for seed in seeds {
        sqlx::query!(
            "INSERT INTO pages (slug, title, body_markdown, body_html, is_system, sort_order)
             VALUES ($1, $2, $3, $4, TRUE, $5)
             ON CONFLICT (slug) DO UPDATE SET is_system = TRUE",
            seed.slug,
            seed.title,
            seed.body_markdown,
            seed.body_html,
            seed.sort_order
        )
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn ensure_starter_faqs(pool: &PgPool, seeds: &[FaqSeed]) -> Result<(), DbError> {
    let mut tx = pool.begin().await?;
    let existing: i64 = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM faqs"#)
        .fetch_one(&mut *tx)
        .await?;
    if existing > 0 {
        return Ok(());
    }
    for (position, seed) in seeds.iter().enumerate() {
        let sort_order = i32::try_from(position).unwrap_or(i32::MAX);
        sqlx::query!(
            "INSERT INTO faqs (question, answer_markdown, answer_html, sort_order) VALUES ($1, $2, $3, $4)",
            seed.question,
            seed.answer_markdown,
            seed.answer_html,
            sort_order
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn list_pages(pool: &PgPool) -> Result<Vec<PageRow>, DbError> {
    let rows = sqlx::query_as!(
        PageRow,
        "SELECT id, slug, title, body_markdown, body_html, meta_description, is_system, is_published,
                show_in_footer, sort_order, updated_at
         FROM pages ORDER BY is_system DESC, sort_order, title"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_page(pool: &PgPool, id: i64) -> Result<Option<PageRow>, DbError> {
    let row = sqlx::query_as!(
        PageRow,
        "SELECT id, slug, title, body_markdown, body_html, meta_description, is_system, is_published,
                show_in_footer, sort_order, updated_at
         FROM pages WHERE id = $1",
        id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn find_page_by_slug(
    pool: &PgPool,
    slug: &str,
    visibility: Visibility,
) -> Result<Option<PageRow>, DbError> {
    let row = sqlx::query_as!(
        PageRow,
        "SELECT id, slug, title, body_markdown, body_html, meta_description, is_system, is_published,
                show_in_footer, sort_order, updated_at
         FROM pages WHERE slug = $1 AND (NOT $2 OR is_published)",
        slug,
        visibility.published_only()
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn footer_links(pool: &PgPool) -> Result<Vec<FooterLink>, DbError> {
    let rows = sqlx::query!(
        "SELECT slug, title FROM pages WHERE is_published AND show_in_footer
         ORDER BY is_system DESC, sort_order, title"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| FooterLink {
            href: page_path(&row.slug),
            title: row.title,
        })
        .collect())
}

pub async fn create_page(
    pool: &PgPool,
    actor_id: i64,
    draft: &PageDraft,
    body_html: &str,
) -> Result<i64, ActionError> {
    let mut tx = pool.begin().await.map_err(DbError::from)?;
    let id = sqlx::query_scalar!(
        "INSERT INTO pages (slug, title, body_markdown, body_html, meta_description, is_published,
                            show_in_footer, sort_order, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
        draft.slug,
        draft.title,
        draft.body_markdown,
        body_html,
        draft.meta_description,
        draft.is_published,
        draft.show_in_footer,
        draft.sort_order,
        actor_id
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(slug_conflict)?;
    record(
        &mut tx,
        actor_id,
        "page.created",
        "page",
        id,
        json!({ "slug": draft.slug, "title": draft.title }),
    )
    .await?;
    tx.commit().await.map_err(DbError::from)?;
    Ok(id)
}

pub async fn update_page(
    pool: &PgPool,
    actor_id: i64,
    id: i64,
    draft: &PageDraft,
    body_html: &str,
) -> Result<(), ActionError> {
    let mut tx = pool.begin().await.map_err(DbError::from)?;
    let updated = sqlx::query!(
        "UPDATE pages SET slug = CASE WHEN is_system THEN slug ELSE $2 END, title = $3, body_markdown = $4,
                body_html = $5, meta_description = $6, is_published = $7, show_in_footer = $8,
                sort_order = $9, updated_by = $10
         WHERE id = $1",
        id,
        draft.slug,
        draft.title,
        draft.body_markdown,
        body_html,
        draft.meta_description,
        draft.is_published,
        draft.show_in_footer,
        draft.sort_order,
        actor_id
    )
    .execute(&mut *tx)
    .await
    .map_err(slug_conflict)?;
    if updated.rows_affected() == 0 {
        return Err(ActionError::NotFound);
    }
    record(
        &mut tx,
        actor_id,
        "page.updated",
        "page",
        id,
        json!({ "slug": draft.slug, "title": draft.title, "published": draft.is_published }),
    )
    .await?;
    tx.commit().await.map_err(DbError::from)?;
    Ok(())
}

pub async fn delete_page(pool: &PgPool, actor_id: i64, id: i64) -> Result<(), ActionError> {
    let mut tx = pool.begin().await.map_err(DbError::from)?;
    let Some(page) = sqlx::query!(
        "SELECT slug, is_system FROM pages WHERE id = $1 FOR UPDATE",
        id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::from)?
    else {
        return Err(ActionError::NotFound);
    };
    if page.is_system {
        return Err(ActionError::Rule(SYSTEM_PAGE_RULE.to_owned()));
    }
    sqlx::query!("DELETE FROM pages WHERE id = $1", id)
        .execute(&mut *tx)
        .await
        .map_err(DbError::from)?;
    record(
        &mut tx,
        actor_id,
        "page.deleted",
        "page",
        id,
        json!({ "slug": page.slug }),
    )
    .await?;
    tx.commit().await.map_err(DbError::from)?;
    Ok(())
}

pub async fn list_faqs(
    pool: &PgPool,
    visibility: Visibility,
    limit: Option<i64>,
) -> Result<Vec<FaqRow>, DbError> {
    let rows = sqlx::query_as!(
        FaqRow,
        "SELECT id, question, answer_markdown, answer_html, sort_order, is_published FROM faqs
         WHERE (NOT $1 OR is_published) ORDER BY sort_order, id LIMIT $2",
        visibility.published_only(),
        limit
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_faq(pool: &PgPool, id: i64) -> Result<Option<FaqRow>, DbError> {
    let row = sqlx::query_as!(
        FaqRow,
        "SELECT id, question, answer_markdown, answer_html, sort_order, is_published FROM faqs WHERE id = $1",
        id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn save_faq(
    pool: &PgPool,
    actor_id: i64,
    id: Option<i64>,
    draft: &FaqDraft,
    answer_html: &str,
) -> Result<i64, ActionError> {
    let mut tx = pool.begin().await.map_err(DbError::from)?;
    let saved = match id {
        Some(id) => sqlx::query_scalar!(
            "UPDATE faqs SET question = $2, answer_markdown = $3, answer_html = $4, is_published = $5, sort_order = $6
             WHERE id = $1 RETURNING id",
            id,
            draft.question,
            draft.answer_markdown,
            answer_html,
            draft.is_published,
            draft.sort_order
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(DbError::from)?,
        None => Some(
            sqlx::query_scalar!(
                "INSERT INTO faqs (question, answer_markdown, answer_html, is_published, sort_order)
                 VALUES ($1, $2, $3, $4, $5) RETURNING id",
                draft.question,
                draft.answer_markdown,
                answer_html,
                draft.is_published,
                draft.sort_order
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(DbError::from)?,
        ),
    };
    let Some(saved) = saved else {
        return Err(ActionError::NotFound);
    };
    let action = if id.is_some() {
        "faq.updated"
    } else {
        "faq.created"
    };
    record(
        &mut tx,
        actor_id,
        action,
        "faq",
        saved,
        json!({ "question": draft.question }),
    )
    .await?;
    tx.commit().await.map_err(DbError::from)?;
    Ok(saved)
}

pub async fn delete_faq(pool: &PgPool, actor_id: i64, id: i64) -> Result<(), ActionError> {
    let mut tx = pool.begin().await.map_err(DbError::from)?;
    let deleted = sqlx::query_scalar!("DELETE FROM faqs WHERE id = $1 RETURNING question", id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(DbError::from)?;
    let Some(question) = deleted else {
        return Err(ActionError::NotFound);
    };
    record(
        &mut tx,
        actor_id,
        "faq.deleted",
        "faq",
        id,
        json!({ "question": question }),
    )
    .await?;
    tx.commit().await.map_err(DbError::from)?;
    Ok(())
}

pub async fn list_testimonials(
    pool: &PgPool,
    visibility: Visibility,
    featured_only: bool,
    limit: Option<i64>,
) -> Result<Vec<TestimonialRow>, DbError> {
    let rows = sqlx::query_as!(
        TestimonialRow,
        "SELECT id, author_name, author_role, city, rating, quote, photo_path, is_featured, is_published, sort_order
         FROM testimonials
         WHERE (NOT $1 OR is_published) AND (NOT $2 OR is_featured)
         ORDER BY sort_order, id DESC LIMIT $3",
        visibility.published_only(),
        featured_only,
        limit
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn find_testimonial(pool: &PgPool, id: i64) -> Result<Option<TestimonialRow>, DbError> {
    let row = sqlx::query_as!(
        TestimonialRow,
        "SELECT id, author_name, author_role, city, rating, quote, photo_path, is_featured, is_published, sort_order
         FROM testimonials WHERE id = $1",
        id
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn save_testimonial(
    pool: &PgPool,
    actor_id: i64,
    id: Option<i64>,
    draft: &TestimonialDraft,
    photo_path: Option<&str>,
) -> Result<i64, ActionError> {
    let mut tx = pool.begin().await.map_err(DbError::from)?;
    let saved = match id {
        Some(id) => sqlx::query_scalar!(
            "UPDATE testimonials SET author_name = $2, author_role = $3, city = $4, rating = $5, quote = $6,
                    photo_path = $7, is_featured = $8, is_published = $9, sort_order = $10
             WHERE id = $1 RETURNING id",
            id,
            draft.author_name,
            draft.author_role,
            draft.city,
            draft.rating,
            draft.quote,
            photo_path,
            draft.is_featured,
            draft.is_published,
            draft.sort_order
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(DbError::from)?,
        None => Some(
            sqlx::query_scalar!(
                "INSERT INTO testimonials (author_name, author_role, city, rating, quote, photo_path, is_featured,
                                           is_published, sort_order)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
                draft.author_name,
                draft.author_role,
                draft.city,
                draft.rating,
                draft.quote,
                photo_path,
                draft.is_featured,
                draft.is_published,
                draft.sort_order
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(DbError::from)?,
        ),
    };
    let Some(saved) = saved else {
        return Err(ActionError::NotFound);
    };
    let action = if id.is_some() {
        "testimonial.updated"
    } else {
        "testimonial.created"
    };
    record(
        &mut tx,
        actor_id,
        action,
        "testimonial",
        saved,
        json!({ "author": draft.author_name, "rating": draft.rating }),
    )
    .await?;
    tx.commit().await.map_err(DbError::from)?;
    Ok(saved)
}

pub async fn delete_testimonial(
    pool: &PgPool,
    actor_id: i64,
    id: i64,
) -> Result<Option<String>, ActionError> {
    let mut tx = pool.begin().await.map_err(DbError::from)?;
    let deleted = sqlx::query!(
        "DELETE FROM testimonials WHERE id = $1 RETURNING author_name, photo_path",
        id
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::from)?;
    let Some(row) = deleted else {
        return Err(ActionError::NotFound);
    };
    record(
        &mut tx,
        actor_id,
        "testimonial.deleted",
        "testimonial",
        id,
        json!({ "author": row.author_name }),
    )
    .await?;
    tx.commit().await.map_err(DbError::from)?;
    Ok(row.photo_path)
}

async fn record(
    tx: &mut Transaction<'_, Postgres>,
    actor_id: i64,
    action: &str,
    entity_type: &str,
    entity_id: i64,
    after: serde_json::Value,
) -> Result<(), ActionError> {
    audit::record(
        &mut **tx,
        AuditEntry {
            action,
            entity_type,
            entity_id,
            actor_user_id: Some(actor_id),
            actor_role: Some(ADMIN_ROLE),
            before: None,
            after: Some(after),
        },
    )
    .await
    .map_err(DbError::from)?;
    Ok(())
}

fn slug_conflict(error: sqlx::Error) -> ActionError {
    match &error {
        sqlx::Error::Database(db) if db.constraint() == Some(PAGES_SLUG_CONSTRAINT) => {
            ActionError::Rule(SLUG_TAKEN_RULE.to_owned())
        }
        _ => ActionError::Db(DbError::from(error)),
    }
}
