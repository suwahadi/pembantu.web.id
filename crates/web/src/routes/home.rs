use askama::Template;
use axum::extract::State;
use axum::response::Html;
use db::catalog::{self, CategorySummary, WorkerCard};
use db::content::{self, FaqRow, TestimonialRow, Visibility};
use db::locations::{self, LocationOption};

use crate::error::AppResult;
use crate::extract::Viewer;
use crate::hero::{Polaroid, polaroids};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Template)]
#[template(path = "home.html")]
struct HomePage {
    ctx: PageContext,
    categories: Vec<CategorySummary>,
    locations: Vec<LocationOption>,
    featured: Vec<WorkerCard>,
    polaroids: Vec<Polaroid>,
    testimonials: Vec<TestimonialRow>,
    faqs: Vec<FaqRow>,
}

const HOME_TESTIMONIALS: i64 = 3;
const HOME_FAQS: i64 = 4;

async fn home_testimonials(state: &AppState) -> AppResult<Vec<TestimonialRow>> {
    let featured = content::list_testimonials(
        &state.pool,
        Visibility::PublishedOnly,
        true,
        Some(HOME_TESTIMONIALS),
    )
    .await?;
    if !featured.is_empty() {
        return Ok(featured);
    }
    Ok(content::list_testimonials(
        &state.pool,
        Visibility::PublishedOnly,
        false,
        Some(HOME_TESTIMONIALS),
    )
    .await?)
}

pub async fn index(State(state): State<AppState>, viewer: Viewer) -> AppResult<Html<String>> {
    let featured = catalog::featured_workers(&state.pool).await?;
    let ctx = viewer.page("").await?;
    render(&HomePage {
        polaroids: polaroids(&ctx.site.hero_cards, &featured),
        ctx,
        categories: catalog::active_categories(&state.pool).await?,
        locations: locations::list(&state.pool).await?,
        featured,
        testimonials: home_testimonials(&state).await?,
        faqs: content::list_faqs(&state.pool, Visibility::PublishedOnly, Some(HOME_FAQS)).await?,
    })
}
