use askama::Template;
use axum::Form;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Uri, header};
use axum::response::{IntoResponse, Redirect, Response};
use db::account_tokens::{self, TokenRecipient};
use domain::account::PasswordResetInput;
use domain::account_token::{self, TokenPurpose};
use domain::validation::FieldErrors;
use serde::Deserialize;

use super::auth::hash_password;
use super::seo::base_url;
use crate::email::{AccountEmail, spawn_account_email};
use crate::error::AppResult;
use crate::extract::{AnyMember, ClientIp, Member, Viewer};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render};

const FORGOT_TITLE: &str = "Lupa Kata Sandi";
const RESET_TITLE: &str = "Atur Ulang Kata Sandi";
const THROTTLED: &str = "Terlalu banyak permintaan. Silakan coba lagi dalam satu jam.";
const RESET_DONE: &str = "Kata sandi berhasil diganti. Silakan masuk dengan kata sandi baru.";
const VERIFIED: &str = "Email berhasil diverifikasi. Terima kasih!";
const LINK_INVALID: &str = "Link verifikasi tidak valid atau sudah kedaluwarsa. Masuk lalu tekan Kirim ulang link untuk mendapatkan link baru.";
const VERIFICATION_SENT: &str = "Link verifikasi sudah dikirim ke email Anda dan berlaku 48 jam.";
const ALREADY_VERIFIED: &str = "Email Anda sudah terverifikasi.";
const EMAIL_UNAVAILABLE: &str = "Pengiriman email belum aktif. Silakan hubungi admin.";
const RESET_SUBJECT: &str = "Atur ulang kata sandi Anda";
const RESET_HEADLINE: &str = "Permintaan atur ulang kata sandi";
const RESET_MESSAGE: &str = "Kami menerima permintaan untuk mengatur ulang kata sandi akun Anda. Klik tombol di bawah dalam 60 menit. Abaikan email ini jika Anda tidak memintanya; kata sandi Anda tidak akan berubah.";
const VERIFY_SUBJECT: &str = "Verifikasi alamat email Anda";
const VERIFY_HEADLINE: &str = "Satu langkah lagi";
const VERIFY_MESSAGE: &str = "Klik tombol di bawah untuk memverifikasi alamat email Anda. Verifikasi diperlukan sebelum membuat kontrak atau menawarkan tenaga kerja. Link berlaku 48 jam.";
const HOME_PATH: &str = "/";
const VERIFY_FIRST: &str =
    "Verifikasi email Anda terlebih dahulu. Klik link yang kami kirim atau tekan Kirim ulang link.";

#[derive(Debug, Default, Deserialize)]
pub struct ForgotForm {
    #[serde(default)]
    email: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct ResetForm {
    #[serde(default)]
    password: String,
    #[serde(default)]
    password_confirmation: String,
}

#[derive(Template)]
#[template(path = "auth/forgot_password.html")]
struct ForgotPage {
    ctx: PageContext,
    email: String,
    sent: bool,
    available: bool,
    error: Option<&'static str>,
}

#[derive(Template)]
#[template(path = "auth/reset_password.html")]
struct ResetPage {
    ctx: PageContext,
    token: String,
    valid: bool,
    errors: FieldErrors,
}

pub async fn forgot_form(State(state): State<AppState>, viewer: Viewer) -> AppResult<Response> {
    forgot_page(&state, &viewer, String::new(), false, None).await
}

pub async fn forgot_submit(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    viewer: Viewer,
    headers: HeaderMap,
    Form(form): Form<ForgotForm>,
) -> AppResult<Response> {
    let email = form.email.trim().to_lowercase();
    if !state.email().is_active() {
        return forgot_page(&state, &viewer, email, false, None).await;
    }
    if !state.limiters.account_email_ip.try_acquire(&ip) {
        return forgot_page(&state, &viewer, email, false, Some(THROTTLED)).await;
    }
    if state.limiters.account_email_target.try_acquire(&email)
        && let Some(user) = account_tokens::active_user_by_email(&state.pool, &email).await?
    {
        let base = base_url(&state, &state.site(), &headers);
        send_token_email(&state, &user, TokenPurpose::PasswordReset, &base).await?;
    }
    forgot_page(&state, &viewer, String::new(), true, None).await
}

pub async fn reset_form(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(token): Path<String>,
) -> AppResult<Response> {
    let valid = is_usable(&state, TokenPurpose::PasswordReset, &token).await?;
    reset_page(&viewer, token, valid, FieldErrors::new()).await
}

pub async fn reset_submit(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(token): Path<String>,
    Form(form): Form<ResetForm>,
) -> AppResult<Response> {
    if !is_usable(&state, TokenPurpose::PasswordReset, &token).await? {
        return reset_page(&viewer, token, false, FieldErrors::new()).await;
    }
    let input = PasswordResetInput {
        password: form.password,
        password_confirmation: form.password_confirmation,
    };
    if let Err(errors) = input.validate() {
        return reset_page(&viewer, token, true, errors).await;
    }
    let password_hash = hash_password(input.password).await?;
    let token_hash = account_token::hash(&token);
    if account_tokens::reset_password(&state.pool, &token_hash, &password_hash)
        .await?
        .is_none()
    {
        return reset_page(&viewer, token, false, FieldErrors::new()).await;
    }
    session::log_out(viewer.session()).await?;
    session::flash(viewer.session(), FlashKind::Success, RESET_DONE).await?;
    Ok(Redirect::to("/login").into_response())
}

pub async fn verify_email(
    State(state): State<AppState>,
    viewer: Viewer,
    Path(token): Path<String>,
) -> AppResult<Response> {
    let verified = if account_token::is_well_formed(&token) {
        account_tokens::verify_email(&state.pool, &account_token::hash(&token))
            .await?
            .is_some()
    } else {
        false
    };
    let (kind, message) = if verified {
        (FlashKind::Success, VERIFIED)
    } else {
        (FlashKind::Error, LINK_INVALID)
    };
    session::flash(viewer.session(), kind, message).await?;
    Ok(Redirect::to(HOME_PATH).into_response())
}

pub async fn resend_verification(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    member: Member<AnyMember>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let back = back_path(&headers);
    let (kind, message) = if member.user.email_verified {
        (FlashKind::Success, ALREADY_VERIFIED)
    } else if !state.email().is_active() {
        (FlashKind::Error, EMAIL_UNAVAILABLE)
    } else if !state.limiters.account_email_ip.try_acquire(&ip)
        || !state
            .limiters
            .account_email_target
            .try_acquire(&member.user.email)
    {
        (FlashKind::Error, THROTTLED)
    } else {
        let recipient = TokenRecipient {
            user_id: member.user.id,
            name: member.user.name.clone(),
            email: member.user.email.clone(),
        };
        let base = base_url(&state, &state.site(), &headers);
        send_token_email(&state, &recipient, TokenPurpose::EmailVerification, &base).await?;
        (FlashKind::Success, VERIFICATION_SENT)
    };
    session::flash(member.session(), kind, message).await?;
    Ok(Redirect::to(&back).into_response())
}

pub(crate) async fn send_verification(
    state: &AppState,
    headers: &HeaderMap,
    recipient: &TokenRecipient,
) -> AppResult<()> {
    if !state.email().is_active() {
        return Ok(());
    }
    state.limiters.account_email_target.record(&recipient.email);
    let base = base_url(state, &state.site(), headers);
    send_token_email(state, recipient, TokenPurpose::EmailVerification, &base).await
}

pub(crate) async fn guard_verified<A>(
    state: &AppState,
    member: &Member<A>,
    back: &str,
) -> AppResult<Option<Response>> {
    if member.user.email_verified || !state.email().is_active() {
        return Ok(None);
    }
    session::flash(member.session(), FlashKind::Error, VERIFY_FIRST).await?;
    Ok(Some(Redirect::to(back).into_response()))
}

async fn send_token_email(
    state: &AppState,
    recipient: &TokenRecipient,
    purpose: TokenPurpose,
    base: &str,
) -> AppResult<()> {
    let token = account_token::issue();
    account_tokens::issue(&state.pool, recipient.user_id, purpose, &token.hash).await?;
    let (path, subject, title, message) = match purpose {
        TokenPurpose::PasswordReset => (
            "reset-password",
            RESET_SUBJECT,
            RESET_HEADLINE,
            RESET_MESSAGE,
        ),
        TokenPurpose::EmailVerification => (
            "verify-email",
            VERIFY_SUBJECT,
            VERIFY_HEADLINE,
            VERIFY_MESSAGE,
        ),
    };
    spawn_account_email(
        state,
        AccountEmail {
            to_email: recipient.email.clone(),
            to_name: recipient.name.clone(),
            subject,
            title,
            message,
            action_url: format!("{base}/{path}/{}", token.raw),
        },
    );
    Ok(())
}

async fn is_usable(state: &AppState, purpose: TokenPurpose, token: &str) -> AppResult<bool> {
    if !account_token::is_well_formed(token) {
        return Ok(false);
    }
    Ok(account_tokens::is_usable(&state.pool, purpose, &account_token::hash(token)).await?)
}

fn back_path(headers: &HeaderMap) -> String {
    headers
        .get(header::REFERER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<Uri>().ok())
        .and_then(|uri| uri.path_and_query().map(|path| path.as_str().to_owned()))
        .filter(|path| path.starts_with('/') && !path.starts_with("//"))
        .unwrap_or_else(|| HOME_PATH.to_owned())
}

async fn forgot_page(
    state: &AppState,
    viewer: &Viewer,
    email: String,
    sent: bool,
    error: Option<&'static str>,
) -> AppResult<Response> {
    let page = ForgotPage {
        ctx: viewer.page(FORGOT_TITLE).await?,
        email,
        sent,
        available: state.email().is_active(),
        error,
    };
    Ok(render(&page)?.into_response())
}

async fn reset_page(
    viewer: &Viewer,
    token: String,
    valid: bool,
    errors: FieldErrors,
) -> AppResult<Response> {
    let page = ResetPage {
        ctx: viewer.page(RESET_TITLE).await?,
        token,
        valid,
        errors,
    };
    Ok(render(&page)?.into_response())
}
