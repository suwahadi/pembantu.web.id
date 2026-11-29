use askama::Template;
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use db::catalog::{
    self, CategorySummary, SearchPage, SortOrder, Visibility, WorkerProfile, WorkerSearch,
};
use db::locations::{self, LocationOption};
use domain::upload::ImageKind;
use serde::Deserialize;

use crate::error::{AppResult, StatusPage};
use crate::extract::{HxTarget, Viewer};
use crate::state::AppState;
use crate::storage::WORKER_PHOTO_DIR;
use crate::views::{PageContext, render, today_in_jakarta};

const RESULTS_TARGET: &str = "worker-results";
const MEDIA_CACHE_CONTROL: &str = "public, max-age=86400";
const RATING_OPTIONS: [(&str, &str); 3] = [
    ("4.5", "4,5 ke atas"),
    ("4", "4 ke atas"),
    ("3", "3 ke atas"),
];

#[derive(Debug, Default, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    kategori: String,
    #[serde(default)]
    lokasi: String,
    #[serde(default)]
    rating: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    urut: String,
    #[serde(default)]
    halaman: Option<i64>,
}

impl SearchQuery {
    fn to_search(&self) -> WorkerSearch {
        WorkerSearch {
            category_slug: non_empty(&self.kategori),
            location_slug: non_empty(&self.lokasi),
            min_rating: self
                .rating
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| (0.0..=5.0).contains(value)),
            keyword: non_empty(&self.q),
            sort: SortOrder::from_code(&self.urut),
            page: self.halaman.unwrap_or(1).max(1),
        }
    }

    pub fn page_url(&self, page: i64) -> String {
        let mut params = Vec::new();
        for (key, value) in [
            ("kategori", &self.kategori),
            ("lokasi", &self.lokasi),
            ("rating", &self.rating),
            ("q", &self.q),
            ("urut", &self.urut),
        ] {
            if !value.trim().is_empty() {
                params.push(format!("{key}={}", encode(value.trim())));
            }
        }
        params.push(format!("halaman={page}"));
        format!("/cari?{}", params.join("&"))
    }

    pub fn is_rating(&self, value: &str) -> bool {
        self.rating == value
    }

    pub fn is_filtered(&self) -> bool {
        [&self.kategori, &self.lokasi, &self.rating, &self.q]
            .iter()
            .any(|value| !value.trim().is_empty())
    }
}

#[derive(Template)]
#[template(path = "catalog/search.html")]
struct SearchPageView {
    ctx: PageContext,
    query: SearchQuery,
    results: SearchPage,
    categories: Vec<CategorySummary>,
    locations: Vec<LocationOption>,
    sorts: [SortOrder; 6],
    ratings: [(&'static str, &'static str); 3],
}

#[derive(Template)]
#[template(path = "catalog/results.html")]
struct ResultsView {
    query: SearchQuery,
    results: SearchPage,
}

#[derive(Template)]
#[template(path = "catalog/worker.html")]
struct WorkerPageView {
    ctx: PageContext,
    worker: WorkerProfile,
    age: Option<i32>,
}

pub async fn search(
    State(state): State<AppState>,
    viewer: Viewer,
    target: HxTarget,
    Query(query): Query<SearchQuery>,
) -> AppResult<Html<String>> {
    let results = catalog::search_workers(&state.pool, &query.to_search()).await?;
    if target.is(RESULTS_TARGET) {
        return render(&ResultsView { query, results });
    }
    render(&SearchPageView {
        ctx: viewer.page("Cari Tenaga Kerja").await?,
        categories: catalog::active_categories(&state.pool).await?,
        locations: locations::list(&state.pool).await?,
        sorts: SortOrder::ALL,
        ratings: RATING_OPTIONS,
        query,
        results,
    })
}

pub async fn legacy_search(RawQuery(query): RawQuery) -> Response {
    let location = match query.filter(|value| !value.is_empty()) {
        Some(query) => format!("/cari?{query}"),
        None => "/cari".to_owned(),
    };
    (
        StatusCode::MOVED_PERMANENTLY,
        [(header::LOCATION, location)],
    )
        .into_response()
}

pub async fn worker(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(public_id): Path<String>,
) -> AppResult<Response> {
    let Some(worker) =
        catalog::find_worker_profile(&state.pool, &public_id, Visibility::PublicOnly).await?
    else {
        return Ok(StatusPage::not_found().into_response());
    };
    let age = worker.age_on(today_in_jakarta());
    let page = WorkerPageView {
        ctx: viewer.page(&worker.name).await?,
        worker,
        age,
    };
    Ok(render(&page)?.into_response())
}

pub async fn worker_photo(State(state): State<AppState>, Path(file): Path<String>) -> Response {
    let Some(kind) = photo_kind(&file) else {
        return StatusPage::not_found().into_response();
    };
    match state
        .storage
        .read(&format!("{WORKER_PHOTO_DIR}/{file}"))
        .await
    {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, kind.mime()),
                (header::CACHE_CONTROL, MEDIA_CACHE_CONTROL),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, StatusPage::not_found()).into_response(),
    }
}

fn photo_kind(file: &str) -> Option<ImageKind> {
    let (stem, extension) = file.rsplit_once('.')?;
    let valid_stem = !stem.is_empty() && stem.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    valid_stem
        .then(|| ImageKind::from_extension(extension))
        .flatten()
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_url_keeps_filters() {
        let query = SearchQuery {
            kategori: "babysitter".into(),
            q: "ibu sari".into(),
            ..SearchQuery::default()
        };
        assert_eq!(
            query.page_url(3),
            "/cari?kategori=babysitter&q=ibu%20sari&halaman=3"
        );
    }

    #[test]
    fn only_generated_photo_names_are_served() {
        assert_eq!(photo_kind("3f2a-11.jpg"), Some(ImageKind::Jpeg));
        assert_eq!(photo_kind("../etc.png"), None);
        assert_eq!(photo_kind("payload.php"), None);
    }
}
