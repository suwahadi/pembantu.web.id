use askama::Template;
use axum::Form;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use db::account_tokens::TokenRecipient;
use db::audit::{self, AuditEntry};
use db::users::{self, UniqueFieldError};
use domain::account::RegistrationInput;
use domain::password::{self, Verification};
use domain::validation::FieldErrors;
use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::extract::{ClientIp, Viewer};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::throttle::throttle_key;
use crate::views::{PageContext, render};

const INVALID_CREDENTIALS: &str = "Email atau kata sandi salah.";
const INACTIVE_ACCOUNT: &str = "Akun Anda dinonaktifkan. Silakan hubungi admin.";
const THROTTLED: &str = "Terlalu banyak percobaan masuk. Silakan coba lagi dalam 1 menit.";
const REGISTER_THROTTLED: &str =
    "Terlalu banyak pendaftaran dari jaringan Anda. Silakan coba lagi nanti.";
const NEW_ACCOUNT_AUTH_VERSION: i32 = 1;
const LOGIN_ACTION: &str = "user.login";
const LOGIN_FAILED_ACTION: &str = "user.login_failed";
const WRONG_PASSWORD_REASON: &str = "kata sandi salah";
const INACTIVE_REASON: &str = "akun nonaktif";
const USER_ENTITY: &str = "user";
const WELCOME: &str = "Akun berhasil dibuat. Selamat datang di Pembantu.web.id!";

#[derive(Debug, Default, Deserialize)]
pub struct LoginForm {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    remember: Option<String>,
}

#[derive(Template)]
#[template(path = "auth/login.html")]
struct LoginPage {
    ctx: PageContext,
    email: String,
    remember: bool,
    error: Option<&'static str>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RegisterForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    password_confirmation: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    terms: Option<String>,
}

#[derive(Template)]
#[template(path = "auth/register.html")]
struct RegisterPage {
    ctx: PageContext,
    name: String,
    email: String,
    phone: String,
    role: String,
    terms: bool,
    errors: FieldErrors,
}

pub async fn login_form(viewer: Viewer) -> AppResult<Response> {
    if let Some(user) = &viewer.user {
        return Ok(Redirect::to(home_path_for(user)).into_response());
    }
    let page = LoginPage {
        ctx: viewer.page("Masuk").await?,
        email: String::new(),
        remember: false,
        error: None,
    };
    Ok(render(&page)?.into_response())
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    viewer: Viewer,
    Form(form): Form<LoginForm>,
) -> AppResult<Response> {
    let key = throttle_key(&ip, &form.email);
    if state.limiters.login.is_blocked(&key) {
        return login_failed(&viewer, &form, THROTTLED).await;
    }
    let email = form.email.trim().to_lowercase();
    let credentials = users::find_credentials(&state.pool, &email).await?;
    let stored_hash = credentials.as_ref().map_or_else(
        || state.timing_guard_hash.to_string(),
        |c| c.password_hash.clone(),
    );
    let verification = verify_password(form.password.clone(), stored_hash).await?;
    let Some(credentials) = credentials else {
        state.limiters.login.record(&key);
        return login_failed(&viewer, &form, INVALID_CREDENTIALS).await;
    };
    let Verification::Valid { needs_rehash } = verification else {
        state.limiters.login.record(&key);
        audit_login(
            &state,
            credentials.user_id,
            LOGIN_FAILED_ACTION,
            &ip,
            Some(WRONG_PASSWORD_REASON),
        );
        return login_failed(&viewer, &form, INVALID_CREDENTIALS).await;
    };
    if !credentials.is_active {
        audit_login(
            &state,
            credentials.user_id,
            LOGIN_FAILED_ACTION,
            &ip,
            Some(INACTIVE_REASON),
        );
        return login_failed(&viewer, &form, INACTIVE_ACCOUNT).await;
    }
    state.limiters.login.reset(&key);
    if needs_rehash {
        let upgraded = hash_password(form.password.clone()).await?;
        users::rehash_password(&state.pool, credentials.user_id, &upgraded).await?;
    }
    users::record_login(&state.pool, credentials.user_id).await?;
    audit_login(&state, credentials.user_id, LOGIN_ACTION, &ip, None);
    session::log_in(
        viewer.session(),
        credentials.user_id,
        credentials.auth_version,
        form.remember.is_some(),
        &state.config,
    )
    .await?;
    let destination = post_login_destination(&state, &viewer, credentials.user_id).await?;
    Ok(Redirect::to(&destination).into_response())
}

fn audit_login(
    state: &AppState,
    user_id: i64,
    action: &'static str,
    ip: &str,
    reason: Option<&'static str>,
) {
    let pool = state.pool.clone();
    let after = serde_json::json!({ "ip": ip, "reason": reason });
    tokio::spawn(async move {
        let entry = AuditEntry {
            action,
            entity_type: USER_ENTITY,
            entity_id: user_id,
            actor_user_id: Some(user_id),
            actor_role: None,
            before: None,
            after: Some(after),
        };
        if let Err(error) = audit::record(&pool, entry).await {
            tracing::warn!(%error, action, "gagal mencatat audit login");
        }
    });
}

async fn login_failed(
    viewer: &Viewer,
    form: &LoginForm,
    error: &'static str,
) -> AppResult<Response> {
    let page = LoginPage {
        ctx: viewer.page("Masuk").await?,
        email: form.email.clone(),
        remember: form.remember.is_some(),
        error: Some(error),
    };
    Ok(render(&page)?.into_response())
}

async fn post_login_destination(
    state: &AppState,
    viewer: &Viewer,
    user_id: i64,
) -> AppResult<String> {
    let user = users::find_session_user(&state.pool, user_id)
        .await?
        .ok_or(AppError::MissingUser)?;
    if user.onboarded_at.is_none() {
        return Ok("/onboarding".to_owned());
    }
    let intended = session::take_intended(viewer.session()).await?;
    Ok(intended.unwrap_or_else(|| home_path_for(&user).to_owned()))
}

pub async fn register_form(viewer: Viewer) -> AppResult<Response> {
    if let Some(user) = &viewer.user {
        return Ok(Redirect::to(home_path_for(user)).into_response());
    }
    let page = RegisterPage {
        ctx: viewer.page("Daftar").await?,
        name: String::new(),
        email: String::new(),
        phone: String::new(),
        role: "visitor".to_owned(),
        terms: false,
        errors: FieldErrors::new(),
    };
    Ok(render(&page)?.into_response())
}

pub async fn register(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    viewer: Viewer,
    headers: HeaderMap,
    Form(form): Form<RegisterForm>,
) -> AppResult<Response> {
    if !state.limiters.register.try_acquire(&ip) {
        let errors = single_error("email", REGISTER_THROTTLED);
        let page = register_failed(&viewer, &form, errors).await?;
        return Ok((StatusCode::TOO_MANY_REQUESTS, page).into_response());
    }
    let input = RegistrationInput {
        name: form.name.clone(),
        email: form.email.clone(),
        phone: form.phone.clone(),
        password: form.password.clone(),
        password_confirmation: form.password_confirmation.clone(),
        role: form.role.clone(),
        terms_accepted: form.terms.is_some(),
    };
    let registration = match input.validate() {
        Ok(registration) => registration,
        Err(errors) => return register_failed(&viewer, &form, errors).await,
    };
    let password_hash = hash_password(registration.password.clone()).await?;
    let user_id = match users::register(&state.pool, &registration, &password_hash).await {
        Ok(user_id) => user_id,
        Err(UniqueFieldError::EmailTaken) => {
            return register_failed(
                &viewer,
                &form,
                single_error("email", "Email ini sudah terdaftar"),
            )
            .await;
        }
        Err(UniqueFieldError::PhoneTaken) => {
            return register_failed(
                &viewer,
                &form,
                single_error("phone", "Nomor telepon sudah terdaftar"),
            )
            .await;
        }
        Err(UniqueFieldError::Db(error)) => return Err(error.into()),
    };
    session::log_in(
        viewer.session(),
        user_id,
        NEW_ACCOUNT_AUTH_VERSION,
        false,
        &state.config,
    )
    .await?;
    let recipient = TokenRecipient {
        user_id,
        name: registration.name.clone(),
        email: registration.email.clone(),
    };
    super::account::send_verification(&state, &headers, &recipient).await?;
    session::flash(viewer.session(), FlashKind::Success, WELCOME).await?;
    Ok(Redirect::to("/onboarding").into_response())
}

async fn register_failed(
    viewer: &Viewer,
    form: &RegisterForm,
    errors: FieldErrors,
) -> AppResult<Response> {
    let page = RegisterPage {
        ctx: viewer.page("Daftar").await?,
        name: form.name.clone(),
        email: form.email.clone(),
        phone: form.phone.clone(),
        role: form.role.clone(),
        terms: form.terms.is_some(),
        errors,
    };
    Ok(render(&page)?.into_response())
}

pub async fn logout(viewer: Viewer) -> AppResult<Redirect> {
    session::log_out(viewer.session()).await?;
    Ok(Redirect::to("/"))
}

pub(super) fn single_error(field: &'static str, message: &str) -> FieldErrors {
    let mut errors = FieldErrors::new();
    errors.add(field, message);
    errors
}

pub(super) fn home_path_for(user: &db::users::SessionUser) -> &'static str {
    domain::role::primary_role(&user.roles).map_or("/", domain::role::Role::home_path)
}

pub(super) async fn hash_password(plain: String) -> AppResult<String> {
    Ok(tokio::task::spawn_blocking(move || password::hash(&plain)).await??)
}

pub(super) async fn verify_password(plain: String, stored: String) -> AppResult<Verification> {
    Ok(tokio::task::spawn_blocking(move || password::verify(&plain, &stored)).await?)
}
