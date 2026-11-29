use sqlx::PgPool;

use crate::error::DbError;

#[derive(Debug, Clone)]
pub struct LocationOption {
    pub id: i64,
    pub city: String,
    pub slug: String,
    pub province: Option<String>,
}

pub async fn list(pool: &PgPool) -> Result<Vec<LocationOption>, DbError> {
    let rows = sqlx::query_as!(
        LocationOption,
        "SELECT id, city, slug, province FROM locations ORDER BY province NULLS LAST, city"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn ids(pool: &PgPool) -> Result<Vec<i64>, DbError> {
    let rows = sqlx::query_scalar!("SELECT id FROM locations")
        .fetch_all(pool)
        .await?;
    Ok(rows)
}
