use askama::Template;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use db::content::{self, FaqRow, PageRow, TestimonialRow, Visibility};
use domain::content::SystemPage;

use crate::error::{AppResult, StatusPage};
use crate::extract::Viewer;
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Template)]
#[template(path = "pages/show.html")]
struct ContentPage {
    ctx: PageContext,
    page: PageRow,
}

#[derive(Template)]
#[template(path = "pages/contact.html")]
struct ContactPage {
    ctx: PageContext,
    page: PageRow,
}

#[derive(Template)]
#[template(path = "pages/faq.html")]
struct FaqPage {
    ctx: PageContext,
    page: PageRow,
    faqs: Vec<FaqRow>,
}

#[derive(Template)]
#[template(path = "pages/testimonials.html")]
struct TestimonialsPage {
    ctx: PageContext,
    testimonials: Vec<TestimonialRow>,
    average: String,
}

pub async fn about(state: State<AppState>, viewer: Viewer) -> AppResult<Response> {
    system(state, viewer, SystemPage::About).await
}

pub async fn terms(state: State<AppState>, viewer: Viewer) -> AppResult<Response> {
    system(state, viewer, SystemPage::Terms).await
}

pub async fn privacy(state: State<AppState>, viewer: Viewer) -> AppResult<Response> {
    system(state, viewer, SystemPage::Privacy).await
}

pub async fn refund(state: State<AppState>, viewer: Viewer) -> AppResult<Response> {
    system(state, viewer, SystemPage::Refund).await
}

pub async fn contact(state: State<AppState>, viewer: Viewer) -> AppResult<Response> {
    system(state, viewer, SystemPage::Contact).await
}

pub async fn faq(state: State<AppState>, viewer: Viewer) -> AppResult<Response> {
    system(state, viewer, SystemPage::Faq).await
}

pub async fn custom(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(slug): Path<String>,
) -> AppResult<Response> {
    match content::find_page_by_slug(&state.pool, &slug, Visibility::PublishedOnly).await? {
        Some(page) if !page.is_system => {
            let ctx = page_context(&viewer, &page).await?;
            Ok(render(&ContentPage { ctx, page })?.into_response())
        }
        _ => Ok(StatusPage::not_found().into_response()),
    }
}

pub async fn testimonials(State(state): State<AppState>, viewer: Viewer) -> AppResult<Response> {
    let testimonials =
        content::list_testimonials(&state.pool, Visibility::PublishedOnly, false, None).await?;
    let page = TestimonialsPage {
        ctx: viewer.page("Testimoni").await?,
        average: average_rating(&testimonials),
        testimonials,
    };
    Ok(render(&page)?.into_response())
}

async fn system(
    State(state): State<AppState>,
    viewer: Viewer,
    kind: SystemPage,
) -> AppResult<Response> {
    let Some(page) =
        content::find_page_by_slug(&state.pool, kind.slug(), Visibility::PublishedOnly).await?
    else {
        return Ok(StatusPage::not_found().into_response());
    };
    let ctx = page_context(&viewer, &page).await?;
    let html = match kind {
        SystemPage::Contact => render(&ContactPage { ctx, page })?,
        SystemPage::Faq => render(&FaqPage {
            ctx,
            page,
            faqs: content::list_faqs(&state.pool, Visibility::PublishedOnly, None).await?,
        })?,
        _ => render(&ContentPage { ctx, page })?,
    };
    Ok(html.into_response())
}

async fn page_context(viewer: &Viewer, page: &PageRow) -> AppResult<PageContext> {
    let mut ctx = viewer.page(&page.title).await?;
    if let Some(description) = &page.meta_description {
        ctx.meta_override = Some(description.clone());
    }
    Ok(ctx)
}

fn average_rating(testimonials: &[TestimonialRow]) -> String {
    if testimonials.is_empty() {
        return String::new();
    }
    let total: i64 = testimonials.iter().map(|row| i64::from(row.rating)).sum();
    let count = i64::try_from(testimonials.len()).unwrap_or(1);
    let tenths = (total * 10 + count / 2) / count;
    format!("{},{}", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn testimonial(rating: i16) -> TestimonialRow {
        TestimonialRow {
            id: 1,
            author_name: "Bu Rahma".to_owned(),
            author_role: None,
            city: None,
            rating,
            quote: "Sangat membantu.".to_owned(),
            photo_path: None,
            is_featured: false,
            is_published: true,
            sort_order: 0,
        }
    }

    #[test]
    fn averages_ratings_with_comma() {
        assert_eq!(average_rating(&[]), "");
        assert_eq!(average_rating(&[testimonial(5), testimonial(4)]), "4,5");
        assert_eq!(
            average_rating(&[testimonial(5), testimonial(5), testimonial(4)]),
            "4,7"
        );
    }
}
