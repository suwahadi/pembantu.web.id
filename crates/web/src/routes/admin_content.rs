use askama::Template;
use axum::Form;
use axum::extract::{Multipart, Path, State};
use axum::response::{Html, IntoResponse, Redirect, Response};
use db::content::{self, FaqRow, PageRow, TestimonialRow, Visibility};
use db::error::ActionError;
use domain::content::{FaqInput, PageInput, SystemPage, TestimonialInput};
use domain::upload::validate_photo;
use domain::validation::FieldErrors;
use serde::Deserialize;

use super::admin_settings::reload;
use super::flash_result;
use crate::error::{AppError, AppResult, StatusPage};
use crate::extract::{AdminOnly, Member};
use crate::markdown;
use crate::multipart::MultipartForm;
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::storage::TESTIMONIAL_DIR;
use crate::views::{PageContext, render};

const PAGES_PATH: &str = "/admin/pages";
const FAQS_PATH: &str = "/admin/faqs";
const TESTIMONIALS_PATH: &str = "/admin/testimonials";
const INVALID_UPLOAD: &str = "Form tidak terbaca. Coba unggah ulang.";

#[derive(Debug, Default, Clone, Deserialize)]
pub struct PageForm {
    #[serde(default)]
    title: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    meta_description: String,
    #[serde(default)]
    body_markdown: String,
    #[serde(default)]
    is_published: Option<String>,
    #[serde(default)]
    show_in_footer: Option<String>,
    #[serde(default)]
    sort_order: String,
}

impl PageForm {
    fn input(&self) -> PageInput {
        PageInput {
            title: self.title.clone(),
            slug: self.slug.clone(),
            meta_description: self.meta_description.clone(),
            body_markdown: self.body_markdown.clone(),
            is_published: self.is_published.is_some(),
            show_in_footer: self.show_in_footer.is_some(),
            sort_order: self.sort_order.clone(),
        }
    }

    fn from_row(row: &PageRow) -> Self {
        Self {
            title: row.title.clone(),
            slug: row.slug.clone(),
            meta_description: row.meta_description.clone().unwrap_or_default(),
            body_markdown: row.body_markdown.clone(),
            is_published: row.is_published.then(|| "1".to_owned()),
            show_in_footer: row.show_in_footer.then(|| "1".to_owned()),
            sort_order: row.sort_order.to_string(),
        }
    }

    fn blank() -> Self {
        Self {
            is_published: Some("1".to_owned()),
            show_in_footer: Some("1".to_owned()),
            ..Self::default()
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct FaqForm {
    #[serde(default)]
    question: String,
    #[serde(default)]
    answer_markdown: String,
    #[serde(default)]
    is_published: Option<String>,
    #[serde(default)]
    sort_order: String,
}

impl FaqForm {
    fn input(&self) -> FaqInput {
        FaqInput {
            question: self.question.clone(),
            answer_markdown: self.answer_markdown.clone(),
            is_published: self.is_published.is_some(),
            sort_order: self.sort_order.clone(),
        }
    }

    fn from_row(row: &FaqRow) -> Self {
        Self {
            question: row.question.clone(),
            answer_markdown: row.answer_markdown.clone(),
            is_published: row.is_published.then(|| "1".to_owned()),
            sort_order: row.sort_order.to_string(),
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct TestimonialForm {
    pub author_name: String,
    pub author_role: String,
    pub city: String,
    pub rating: String,
    pub quote: String,
    pub is_featured: bool,
    pub is_published: bool,
    pub sort_order: String,
    pub photo_path: Option<String>,
}

impl TestimonialForm {
    fn input(&self) -> TestimonialInput {
        TestimonialInput {
            author_name: self.author_name.clone(),
            author_role: self.author_role.clone(),
            city: self.city.clone(),
            rating: self.rating.clone(),
            quote: self.quote.clone(),
            is_featured: self.is_featured,
            is_published: self.is_published,
            sort_order: self.sort_order.clone(),
        }
    }

    fn from_row(row: &TestimonialRow) -> Self {
        Self {
            author_name: row.author_name.clone(),
            author_role: row.author_role.clone().unwrap_or_default(),
            city: row.city.clone().unwrap_or_default(),
            rating: row.rating.to_string(),
            quote: row.quote.clone(),
            is_featured: row.is_featured,
            is_published: row.is_published,
            sort_order: row.sort_order.to_string(),
            photo_path: row.photo_path.clone(),
        }
    }

    fn from_upload(upload: &MultipartForm, photo_path: Option<String>) -> Self {
        Self {
            author_name: upload.text("author_name"),
            author_role: upload.text("author_role"),
            city: upload.text("city"),
            rating: upload.text("rating"),
            quote: upload.text("quote"),
            is_featured: upload.checked("is_featured"),
            is_published: upload.checked("is_published"),
            sort_order: upload.text("sort_order"),
            photo_path,
        }
    }

    pub fn is_rating(&self, value: &i16) -> bool {
        self.rating == value.to_string()
    }
}

#[derive(Template)]
#[template(path = "admin/pages.html")]
struct PagesPage {
    ctx: PageContext,
    pages: Vec<PageRow>,
}

#[derive(Template)]
#[template(path = "admin/page_form.html")]
struct PageFormPage {
    ctx: PageContext,
    form: PageForm,
    errors: FieldErrors,
    action: String,
    system: Option<SystemPage>,
    preview: String,
    public_path: Option<String>,
}

#[derive(Template)]
#[template(path = "admin/faqs.html")]
struct FaqsPage {
    ctx: PageContext,
    faqs: Vec<FaqRow>,
}

#[derive(Template)]
#[template(path = "admin/faq_form.html")]
struct FaqFormPage {
    ctx: PageContext,
    form: FaqForm,
    errors: FieldErrors,
    action: String,
    preview: String,
}

#[derive(Template)]
#[template(path = "admin/testimonials.html")]
struct TestimonialsPage {
    ctx: PageContext,
    testimonials: Vec<TestimonialRow>,
}

#[derive(Template)]
#[template(path = "admin/testimonial_form.html")]
struct TestimonialFormPage {
    ctx: PageContext,
    form: TestimonialForm,
    errors: FieldErrors,
    action: String,
    ratings: [i16; 5],
}

#[derive(Debug, Default, Deserialize)]
pub struct PreviewForm {
    #[serde(default)]
    body_markdown: String,
    #[serde(default)]
    answer_markdown: String,
}

pub async fn preview(_member: Member<AdminOnly>, Form(form): Form<PreviewForm>) -> Html<String> {
    let source = if form.body_markdown.is_empty() {
        form.answer_markdown
    } else {
        form.body_markdown
    };
    Html(markdown::render(&source))
}

pub async fn pages_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
) -> AppResult<Response> {
    let page = PagesPage {
        ctx: member.page("Halaman").await?,
        pages: content::list_pages(&state.pool).await?,
    };
    Ok(render(&page)?.into_response())
}

pub async fn page_new(member: Member<AdminOnly>) -> AppResult<Response> {
    render_page_form(&member, PageForm::blank(), FieldErrors::new(), None).await
}

pub async fn page_create(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Form(form): Form<PageForm>,
) -> AppResult<Response> {
    let draft = match form.input().validate() {
        Ok(draft) => draft,
        Err(errors) => return render_page_form(&member, form, errors, None).await,
    };
    let html = markdown::render(&draft.body_markdown);
    match content::create_page(&state.pool, member.user.id, &draft, &html).await {
        Ok(_) => {
            reload(&state).await?;
            flash_result(&member, Ok("Halaman dibuat.".to_owned()), PAGES_PATH).await
        }
        Err(ActionError::Rule(message)) => {
            render_page_form(&member, form, single("slug", &message), None).await
        }
        Err(error) => flash_result(&member, Err(error), PAGES_PATH).await,
    }
}

pub async fn page_edit(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let Some(row) = content::find_page(&state.pool, id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    render_page_form(
        &member,
        PageForm::from_row(&row),
        FieldErrors::new(),
        Some(&row),
    )
    .await
}

pub async fn page_update(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<PageForm>,
) -> AppResult<Response> {
    let Some(row) = content::find_page(&state.pool, id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    let system = row
        .is_system
        .then(|| SystemPage::from_slug(&row.slug))
        .flatten();
    let draft = match form.input().validate_for(system) {
        Ok(draft) => draft,
        Err(errors) => return render_page_form(&member, form, errors, Some(&row)).await,
    };
    let html = markdown::render(&draft.body_markdown);
    match content::update_page(&state.pool, member.user.id, id, &draft, &html).await {
        Ok(()) => {
            reload(&state).await?;
            flash_result(&member, Ok("Halaman diperbarui.".to_owned()), PAGES_PATH).await
        }
        Err(ActionError::Rule(message)) => {
            render_page_form(&member, form, single("slug", &message), Some(&row)).await
        }
        Err(error) => flash_result(&member, Err(error), PAGES_PATH).await,
    }
}

pub async fn page_delete(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let result = content::delete_page(&state.pool, member.user.id, id).await;
    if result.is_ok() {
        reload(&state).await?;
    }
    flash_result(
        &member,
        result.map(|()| "Halaman dihapus.".to_owned()),
        PAGES_PATH,
    )
    .await
}

pub async fn faqs_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
) -> AppResult<Response> {
    let page = FaqsPage {
        ctx: member.page("FAQ").await?,
        faqs: content::list_faqs(&state.pool, Visibility::All, None).await?,
    };
    Ok(render(&page)?.into_response())
}

pub async fn faq_new(member: Member<AdminOnly>) -> AppResult<Response> {
    let form = FaqForm {
        is_published: Some("1".to_owned()),
        ..FaqForm::default()
    };
    render_faq_form(
        &member,
        form,
        FieldErrors::new(),
        FAQS_PATH.to_owned() + "/new",
    )
    .await
}

pub async fn faq_create(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Form(form): Form<FaqForm>,
) -> AppResult<Response> {
    save_faq(&state, &member, None, form, FAQS_PATH.to_owned() + "/new").await
}

pub async fn faq_edit(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let Some(row) = content::find_faq(&state.pool, id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    render_faq_form(
        &member,
        FaqForm::from_row(&row),
        FieldErrors::new(),
        format!("{FAQS_PATH}/{id}"),
    )
    .await
}

pub async fn faq_update(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<FaqForm>,
) -> AppResult<Response> {
    save_faq(&state, &member, Some(id), form, format!("{FAQS_PATH}/{id}")).await
}

pub async fn faq_delete(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let result = content::delete_faq(&state.pool, member.user.id, id).await;
    flash_result(
        &member,
        result.map(|()| "FAQ dihapus.".to_owned()),
        FAQS_PATH,
    )
    .await
}

pub async fn testimonials_index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
) -> AppResult<Response> {
    let page = TestimonialsPage {
        ctx: member.page("Testimoni").await?,
        testimonials: content::list_testimonials(&state.pool, Visibility::All, false, None).await?,
    };
    Ok(render(&page)?.into_response())
}

pub async fn testimonial_new(member: Member<AdminOnly>) -> AppResult<Response> {
    let form = TestimonialForm {
        rating: "5".to_owned(),
        is_published: true,
        ..TestimonialForm::default()
    };
    render_testimonial_form(
        &member,
        form,
        FieldErrors::new(),
        TESTIMONIALS_PATH.to_owned() + "/new",
    )
    .await
}

pub async fn testimonial_create(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    multipart: Multipart,
) -> AppResult<Response> {
    save_testimonial(
        &state,
        &member,
        None,
        multipart,
        TESTIMONIALS_PATH.to_owned() + "/new",
    )
    .await
}

pub async fn testimonial_edit(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let Some(row) = content::find_testimonial(&state.pool, id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    render_testimonial_form(
        &member,
        TestimonialForm::from_row(&row),
        FieldErrors::new(),
        format!("{TESTIMONIALS_PATH}/{id}"),
    )
    .await
}

pub async fn testimonial_update(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    multipart: Multipart,
) -> AppResult<Response> {
    save_testimonial(
        &state,
        &member,
        Some(id),
        multipart,
        format!("{TESTIMONIALS_PATH}/{id}"),
    )
    .await
}

pub async fn testimonial_delete(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let result = content::delete_testimonial(&state.pool, member.user.id, id).await;
    if let Ok(Some(photo)) = &result {
        state.storage.delete(photo).await;
    }
    flash_result(
        &member,
        result.map(|_| "Testimoni dihapus.".to_owned()),
        TESTIMONIALS_PATH,
    )
    .await
}

async fn save_faq(
    state: &AppState,
    member: &Member<AdminOnly>,
    id: Option<i64>,
    form: FaqForm,
    action: String,
) -> AppResult<Response> {
    let draft = match form.input().validate() {
        Ok(draft) => draft,
        Err(errors) => return render_faq_form(member, form, errors, action).await,
    };
    let html = markdown::render(&draft.answer_markdown);
    let result = content::save_faq(&state.pool, member.user.id, id, &draft, &html).await;
    flash_result(
        member,
        result.map(|_| "FAQ disimpan.".to_owned()),
        FAQS_PATH,
    )
    .await
}

async fn save_testimonial(
    state: &AppState,
    member: &Member<AdminOnly>,
    id: Option<i64>,
    multipart: Multipart,
    action: String,
) -> AppResult<Response> {
    let Ok(upload) = MultipartForm::read(multipart).await else {
        session::flash(member.session(), FlashKind::Error, INVALID_UPLOAD).await?;
        return Ok(Redirect::to(&action).into_response());
    };
    let existing = match id {
        Some(id) => match content::find_testimonial(&state.pool, id).await? {
            Some(row) => row.photo_path,
            None => return Ok(StatusPage::not_found().into_response()),
        },
        None => None,
    };
    let remove_photo = upload.checked("remove_photo");
    let kept = existing.clone().filter(|_| !remove_photo);
    let form = TestimonialForm::from_upload(&upload, kept.clone());
    let validated = form.input().validate();
    let checked_photo = upload
        .file("photo")
        .map(|bytes| validate_photo(bytes).map(|kind| (kind, bytes)));
    let (draft, photo) = match (validated, checked_photo.transpose()) {
        (Ok(draft), Ok(photo)) => (draft, photo),
        (validated, photo) => {
            let mut errors = validated.err().unwrap_or_default();
            if let Err(error) = photo {
                errors.add("photo", error.to_string());
            }
            return render_testimonial_form(member, form, errors, action).await;
        }
    };
    let new_path = match photo {
        Some((kind, bytes)) => Some(
            state
                .storage
                .save_image(TESTIMONIAL_DIR, kind, bytes)
                .await
                .map_err(AppError::Storage)?,
        ),
        None => None,
    };
    let final_path = new_path.clone().or(kept);
    match content::save_testimonial(
        &state.pool,
        member.user.id,
        id,
        &draft,
        final_path.as_deref(),
    )
    .await
    {
        Ok(_) => {
            if let Some(old) = existing.filter(|old| Some(old) != final_path.as_ref()) {
                state.storage.delete(&old).await;
            }
            flash_result(
                member,
                Ok("Testimoni disimpan.".to_owned()),
                TESTIMONIALS_PATH,
            )
            .await
        }
        Err(error) => {
            if let Some(path) = new_path {
                state.storage.delete(&path).await;
            }
            flash_result(member, Err(error), TESTIMONIALS_PATH).await
        }
    }
}

async fn render_page_form(
    member: &Member<AdminOnly>,
    form: PageForm,
    errors: FieldErrors,
    row: Option<&PageRow>,
) -> AppResult<Response> {
    let system = row
        .filter(|row| row.is_system)
        .and_then(|row| SystemPage::from_slug(&row.slug));
    let page = PageFormPage {
        ctx: member
            .page(if row.is_some() {
                "Ubah Halaman"
            } else {
                "Tambah Halaman"
            })
            .await?,
        preview: markdown::render(&form.body_markdown),
        action: row.map_or_else(
            || format!("{PAGES_PATH}/new"),
            |row| format!("{PAGES_PATH}/{}", row.id),
        ),
        public_path: row.map(PageRow::path),
        form,
        errors,
        system,
    };
    Ok(render(&page)?.into_response())
}

async fn render_faq_form(
    member: &Member<AdminOnly>,
    form: FaqForm,
    errors: FieldErrors,
    action: String,
) -> AppResult<Response> {
    let page = FaqFormPage {
        ctx: member.page("FAQ").await?,
        preview: markdown::render(&form.answer_markdown),
        form,
        errors,
        action,
    };
    Ok(render(&page)?.into_response())
}

async fn render_testimonial_form(
    member: &Member<AdminOnly>,
    form: TestimonialForm,
    errors: FieldErrors,
    action: String,
) -> AppResult<Response> {
    let page = TestimonialFormPage {
        ctx: member.page("Testimoni").await?,
        form,
        errors,
        action,
        ratings: [5, 4, 3, 2, 1],
    };
    Ok(render(&page)?.into_response())
}

fn single(field: &'static str, message: &str) -> FieldErrors {
    let mut errors = FieldErrors::new();
    errors.add(field, message.to_owned());
    errors
}
