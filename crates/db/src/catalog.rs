use sqlx::PgPool;

use crate::error::DbError;

#[derive(Debug, Clone)]
pub struct CategorySummary {
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub icon: Option<String>,
}

pub async fn active_categories(pool: &PgPool) -> Result<Vec<CategorySummary>, DbError> {
    let rows = sqlx::query_as!(
        CategorySummary,
        "SELECT name, slug, description, icon FROM service_categories
         WHERE is_active ORDER BY sort_order, name"
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

impl CategorySummary {
    pub fn initial(&self) -> String {
        self.name
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default()
    }
}
