use std::collections::{HashMap, HashSet};

use askama::Template;
use axum::Form;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Redirect, Response};
use db::email_queue::QueueStats;
use db::settings::SettingWrite;
use domain::role::Role;
use domain::settings::{
    SettingGroup, SettingKey, SettingKind, SettingSpec, normalize, secret_hint, specs_for,
    toggle_value,
};
use serde::Deserialize;

use crate::email::EmailKind;
use crate::email_catalog::{CatalogRow, KIND_FIELD_PREFIX, KindToggle};
use crate::error::{AppError, AppResult, StatusPage};
use crate::extract::{AdminOnly, Member};
use crate::hero::{Polaroid, polaroids};
use crate::multipart::MultipartForm;
use crate::session::{self, FlashKind};
use crate::settings::{ResolvedValue, ValueSource, hero_subtitle_html, hero_title_html};
use crate::state::AppState;
use crate::storage::BRANDING_DIR;
use crate::uploads;
use crate::views::{PageContext, render};

const CLEAR_PREFIX: &str = "clear:";
const PAGE_TITLE: &str = "Pengaturan";
const SAVED_MESSAGE: &str = "Pengaturan disimpan dan langsung berlaku.";
const INVALID_UPLOAD: &str = "Form tidak terbaca. Coba unggah ulang.";
const EMAIL_KINDS_SAVED: &str = "Pengaturan jenis email disimpan dan langsung berlaku.";
const TEST_SENT: &str = "Email uji terkirim. Periksa kotak masuk Anda.";
const NOTIFICATION_PATH: &str = "/api/payment/notification";

#[derive(Debug, Default, Deserialize)]
pub struct TabQuery {
    #[serde(default)]
    tab: String,
}

#[derive(Debug, Clone)]
pub struct TabLink {
    pub code: &'static str,
    pub label: &'static str,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct ChoiceOption {
    pub value: &'static str,
    pub label: &'static str,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct FieldView {
    pub code: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub input: &'static str,
    pub value: String,
    pub checked: bool,
    pub min: i64,
    pub max: i64,
    pub options: Vec<ChoiceOption>,
    pub secret_state: String,
    pub uses_fallback: bool,
    pub unreadable: bool,
}

impl FieldView {
    pub fn is(&self, input: &str) -> bool {
        self.input == input
    }
}

#[derive(Template)]
#[template(path = "admin/settings.html")]
struct SettingsPage {
    ctx: PageContext,
    tabs: Vec<TabLink>,
    group_code: &'static str,
    group_label: &'static str,
    fields: Vec<FieldView>,
    errors: Vec<String>,
    can_store_secrets: bool,
    notification_url: String,
    email_stats: QueueStats,
    email_ready: bool,
    admin_email: String,
    email_previews: [EmailKind; 4],
    email_kinds: Vec<KindToggle>,
    mandatory_emails: [EmailKind; 2],
    hero_title_html: String,
    hero_subtitle_html: String,
    polaroids: Vec<Polaroid>,
}

impl SettingsPage {
    fn is_tab(&self, code: &str) -> bool {
        self.group_code == code
    }
}

pub async fn show(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<TabQuery>,
) -> AppResult<Response> {
    let group = SettingGroup::from_code(&query.tab).unwrap_or(SettingGroup::General);
    render_page(&state, &member, group, &HashMap::new(), Vec::new()).await
}

pub async fn save(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(tab): Path<String>,
    multipart: Multipart,
) -> AppResult<Response> {
    let Some(group) = SettingGroup::from_code(&tab) else {
        return Ok(StatusPage::not_found().into_response());
    };
    let Ok(form) = MultipartForm::read(multipart).await else {
        session::flash(member.session(), FlashKind::Error, INVALID_UPLOAD).await?;
        return Ok(Redirect::to(&tab_url(group)).into_response());
    };
    let collected = collect(&state, group, &form).await?;
    if !collected.errors.is_empty() {
        for path in &collected.new_files {
            state.storage.delete(path).await;
        }
        return render_page(&state, &member, group, &collected.posted, collected.errors).await;
    }
    db::settings::save(&state.pool, member.user.id, group.code(), &collected.writes).await?;
    for path in &collected.replaced_files {
        state.storage.delete(path).await;
    }
    reload(&state).await?;
    session::flash(member.session(), FlashKind::Success, SAVED_MESSAGE).await?;
    Ok(Redirect::to(&tab_url(group)).into_response())
}

pub async fn save_email_kinds(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Form(form): Form<HashMap<String, String>>,
) -> AppResult<Response> {
    let known = crate::email_catalog::known_kinds();
    let enabled: HashSet<String> = form
        .keys()
        .filter_map(|key| key.strip_prefix(KIND_FIELD_PREFIX))
        .filter(|kind| known.contains(kind))
        .map(str::to_owned)
        .collect();
    db::email_preferences::save(&state.pool, member.user.id, &known, &enabled).await?;
    session::flash(member.session(), FlashKind::Success, EMAIL_KINDS_SAVED).await?;
    Ok(Redirect::to(&tab_url(SettingGroup::Email)).into_response())
}

pub async fn send_test_email(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
) -> AppResult<Response> {
    let (kind, message) =
        match crate::email::send_test(&state, &member.user.email, &member.user.name).await {
            Ok(()) => (FlashKind::Success, TEST_SENT.to_owned()),
            Err(error) => (FlashKind::Error, format!("Email uji gagal: {error}")),
        };
    session::flash(member.session(), kind, message).await?;
    Ok(Redirect::to(&tab_url(SettingGroup::Email)).into_response())
}

pub async fn preview_email(
    State(state): State<AppState>,
    _member: Member<AdminOnly>,
    headers: HeaderMap,
    Path(kind): Path<String>,
) -> AppResult<Response> {
    let Some(kind) = EmailKind::from_code(&kind) else {
        return Ok(StatusPage::not_found().into_response());
    };
    let base = super::seo::base_url(&state, &state.site(), &headers);
    let html = crate::email::preview(&state, kind, &base)
        .map_err(|error| AppError::Unexpected(error.to_string()))?;
    Ok(Html(html).into_response())
}

#[derive(Template)]
#[template(path = "admin/email_catalog.html")]
struct EmailCatalogPage {
    ctx: PageContext,
    site_name: String,
    account_emails: [EmailKind; 3],
    rows: Vec<CatalogRow>,
    disabled: HashSet<String>,
}

impl EmailCatalogPage {
    fn is_active(&self, kind: &str) -> bool {
        !self.disabled.contains(kind)
    }

    fn rows_for(&self, role: &str) -> Vec<&CatalogRow> {
        self.rows
            .iter()
            .filter(|row| row.role_code() == role)
            .collect()
    }
}

pub async fn email_catalog(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
) -> AppResult<Response> {
    let page = EmailCatalogPage {
        ctx: member.page("Katalog Email").await?,
        site_name: state.site().name.clone(),
        account_emails: EmailKind::ACCOUNT,
        rows: crate::email_catalog::rows(),
        disabled: db::email_preferences::disabled_kinds(&state.pool).await?,
    };
    Ok(render(&page)?.into_response())
}

pub async fn preview_notification_email(
    State(state): State<AppState>,
    _member: Member<AdminOnly>,
    headers: HeaderMap,
    Path((kind, role)): Path<(String, String)>,
) -> AppResult<Response> {
    let Ok(role) = role.parse::<Role>() else {
        return Ok(StatusPage::not_found().into_response());
    };
    let base = super::seo::base_url(&state, &state.site(), &headers);
    match crate::email::preview_notification(&state, &kind, role, &base)
        .map_err(|error| AppError::Unexpected(error.to_string()))?
    {
        Some(html) => Ok(Html(html).into_response()),
        None => Ok(StatusPage::not_found().into_response()),
    }
}

#[derive(Template)]
#[template(path = "admin/hero_preview.html")]
struct HeroPreview {
    hero_title_html: String,
    hero_subtitle_html: String,
}

pub async fn preview_hero(
    _member: Member<AdminOnly>,
    Form(form): Form<HashMap<String, String>>,
) -> AppResult<Response> {
    let field = |key: SettingKey| form.get(key.spec().code).map(String::as_str);
    let preview = HeroPreview {
        hero_title_html: hero_title_html(field(SettingKey::HeroTitle)),
        hero_subtitle_html: hero_subtitle_html(field(SettingKey::HeroSubtitle)),
    };
    Ok(Html(preview.render()?).into_response())
}

pub(crate) async fn reload(state: &AppState) -> AppResult<()> {
    state
        .load_settings()
        .await
        .map_err(|error| AppError::Unexpected(error.to_string()))
}

fn tab_url(group: SettingGroup) -> String {
    format!("/admin/settings?tab={}", group.code())
}

#[derive(Default)]
struct Collected {
    writes: Vec<SettingWrite>,
    errors: Vec<String>,
    posted: HashMap<&'static str, String>,
    new_files: Vec<String>,
    replaced_files: Vec<String>,
}

async fn collect(
    state: &AppState,
    group: SettingGroup,
    form: &MultipartForm,
) -> AppResult<Collected> {
    let current = state.settings.current();
    let mut collected = Collected::default();
    for spec in specs_for(group) {
        let cleared = form.checked(&format!("{CLEAR_PREFIX}{}", spec.code));
        match spec.kind {
            SettingKind::Toggle => collected.writes.push(plain(
                spec,
                Some(toggle_value(form.checked(spec.code)).to_owned()),
            )),
            SettingKind::Secret => collect_secret(state, spec, form, cleared, &mut collected),
            SettingKind::Image => {
                let previous = current
                    .values
                    .get(spec.code)
                    .filter(|value| value.source == ValueSource::Database)
                    .map(|value| value.value.clone());
                collect_image(
                    state,
                    spec,
                    form.file(spec.code),
                    cleared,
                    previous,
                    &mut collected,
                )
                .await?;
            }
            _ => {
                let raw = form.text(spec.code);
                collected.posted.insert(spec.code, raw.clone());
                match normalize(spec, &raw) {
                    Ok(value) if value.is_empty() => collected.writes.push(plain(spec, None)),
                    Ok(value) => collected.writes.push(plain(spec, Some(value))),
                    Err(error) => collected.errors.push(error.to_string()),
                }
            }
        }
    }
    Ok(collected)
}

fn plain(spec: &SettingSpec, value: Option<String>) -> SettingWrite {
    SettingWrite {
        key: spec.code,
        value,
        is_secret: false,
    }
}

fn collect_secret(
    state: &AppState,
    spec: &SettingSpec,
    form: &MultipartForm,
    cleared: bool,
    collected: &mut Collected,
) {
    if cleared {
        collected.writes.push(SettingWrite {
            key: spec.code,
            value: None,
            is_secret: true,
        });
        return;
    }
    let raw = form.text(spec.code);
    let value = match normalize(spec, &raw) {
        Ok(value) if value.is_empty() => return,
        Ok(value) => value,
        Err(error) => {
            collected.errors.push(error.to_string());
            return;
        }
    };
    match state.settings.seal(spec.key, &value) {
        Ok(sealed) => collected.writes.push(SettingWrite {
            key: spec.code,
            value: Some(sealed),
            is_secret: true,
        }),
        Err(error) => collected.errors.push(error.to_string()),
    }
}

async fn collect_image(
    state: &AppState,
    spec: &SettingSpec,
    upload: Option<&[u8]>,
    cleared: bool,
    previous: Option<String>,
    collected: &mut Collected,
) -> AppResult<()> {
    if let Some(bytes) = upload {
        let image = match uploads::photo(bytes).await {
            Ok(image) => image,
            Err(error) => {
                collected.errors.push(format!("{}: {error}", spec.label));
                return Ok(());
            }
        };
        let path = state
            .storage
            .save_upload(BRANDING_DIR, &image)
            .await
            .map_err(AppError::Storage)?;
        collected.new_files.push(path.clone());
        collected.replaced_files.extend(previous);
        collected.writes.push(plain(spec, Some(path)));
    } else if cleared {
        collected.replaced_files.extend(previous);
        collected.writes.push(plain(spec, None));
    }
    Ok(())
}

async fn render_page(
    state: &AppState,
    member: &Member<AdminOnly>,
    group: SettingGroup,
    posted: &HashMap<&'static str, String>,
    errors: Vec<String>,
) -> AppResult<Response> {
    let email_kinds = if group == SettingGroup::Email {
        crate::email_catalog::toggles(&db::email_preferences::disabled_kinds(&state.pool).await?)
    } else {
        Vec::new()
    };
    let current = state.settings.current();
    let polaroids = if group == SettingGroup::Home {
        polaroids(
            &current.site.hero_cards,
            &db::catalog::featured_workers(&state.pool).await?,
        )
    } else {
        Vec::new()
    };
    let fields = specs_for(group)
        .map(|spec| field_view(spec, current.values.get(spec.code), posted.get(spec.code)))
        .collect();
    let page = SettingsPage {
        ctx: member.page(PAGE_TITLE).await?,
        tabs: SettingGroup::ALL
            .into_iter()
            .map(|tab| TabLink {
                code: tab.code(),
                label: tab.label(),
                active: tab == group,
            })
            .collect(),
        group_code: group.code(),
        group_label: group.label(),
        fields,
        errors,
        can_store_secrets: state.settings.can_store_secrets(),
        notification_url: current.site.absolute_url(NOTIFICATION_PATH),
        email_stats: db::email_queue::stats(&state.pool).await?,
        email_ready: current.email.is_configured(),
        admin_email: member.user.email.clone(),
        email_previews: EmailKind::ALL,
        email_kinds,
        mandatory_emails: [EmailKind::Verification, EmailKind::PasswordReset],
        hero_title_html: posted.get(SettingKey::HeroTitle.spec().code).map_or_else(
            || current.site.hero_title_html.clone(),
            |raw| hero_title_html(Some(raw)),
        ),
        hero_subtitle_html: posted
            .get(SettingKey::HeroSubtitle.spec().code)
            .map_or_else(
                || current.site.hero_subtitle_html.clone(),
                |raw| hero_subtitle_html(Some(raw)),
            ),
        polaroids,
    };
    Ok(render(&page)?.into_response())
}

fn field_view(
    spec: &'static SettingSpec,
    resolved: Option<&ResolvedValue>,
    posted: Option<&String>,
) -> FieldView {
    let value = resolved
        .map(|resolved| resolved.value.clone())
        .unwrap_or_default();
    let source = resolved.map_or(ValueSource::Empty, |resolved| resolved.source);
    let (input, min, max) = match spec.kind {
        SettingKind::Text => ("text", 0, 0),
        SettingKind::LongText => ("textarea", 0, 0),
        SettingKind::Url => ("url", 0, 0),
        SettingKind::Email => ("email", 0, 0),
        SettingKind::Phone => ("tel", 0, 0),
        SettingKind::Toggle => ("toggle", 0, 0),
        SettingKind::Integer { min, max } => ("number", min, max),
        SettingKind::Secret => ("secret", 0, 0),
        SettingKind::Image => ("image", 0, 0),
        SettingKind::Rating => ("text", 0, 0),
        SettingKind::Choice(_) => ("choice", 0, 0),
    };
    let options = match spec.kind {
        SettingKind::Choice(choices) => choices
            .iter()
            .map(|(code, label)| ChoiceOption {
                value: code,
                label,
                selected: *code == value,
            })
            .collect(),
        _ => Vec::new(),
    };
    FieldView {
        code: spec.code,
        label: spec.label,
        help: spec.help,
        input,
        checked: value == toggle_value(true),
        secret_state: secret_state(spec, source, &value),
        value: if spec.kind == SettingKind::Secret {
            String::new()
        } else {
            posted.cloned().unwrap_or(value)
        },
        min,
        max,
        options,
        uses_fallback: source == ValueSource::Fallback,
        unreadable: resolved.is_some_and(|resolved| resolved.unreadable),
    }
}

fn secret_state(spec: &SettingSpec, source: ValueSource, value: &str) -> String {
    if spec.kind != SettingKind::Secret {
        return String::new();
    }
    match source {
        ValueSource::Database => format!("Tersimpan terenkripsi ({})", secret_hint(value)),
        ValueSource::Fallback => format!("Memakai nilai .env server ({})", secret_hint(value)),
        ValueSource::Empty => "Belum diisi".to_owned(),
    }
}
