use askama::Template;
use axum::extract::State;
use axum::response::Html;
use db::catalog::{self, CategorySummary, WorkerCard};
use db::locations::{self, LocationOption};

use crate::error::AppResult;
use crate::extract::Viewer;
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Template)]
#[template(path = "home.html")]
struct HomePage {
    ctx: PageContext,
    categories: Vec<CategorySummary>,
    locations: Vec<LocationOption>,
    featured: Vec<WorkerCard>,
}

pub async fn index(State(state): State<AppState>, viewer: Viewer) -> AppResult<Html<String>> {
    render(&HomePage {
        ctx: viewer.page("").await?,
        categories: catalog::active_categories(&state.pool).await?,
        locations: locations::list(&state.pool).await?,
        featured: catalog::featured_workers(&state.pool).await?,
    })
}
