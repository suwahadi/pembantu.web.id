use askama::Template;
use axum::extract::State;
use axum::response::Html;
use db::catalog::{self, CategorySummary};

use crate::error::AppResult;
use crate::extract::Viewer;
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Template)]
#[template(path = "home.html")]
struct HomePage {
    ctx: PageContext,
    categories: Vec<CategorySummary>,
}

pub async fn index(State(state): State<AppState>, viewer: Viewer) -> AppResult<Html<String>> {
    let categories = catalog::active_categories(&state.pool).await?;
    render(&HomePage {
        ctx: viewer.page("").await?,
        categories,
    })
}
