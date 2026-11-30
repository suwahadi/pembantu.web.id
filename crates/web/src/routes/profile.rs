use askama::Template;
use axum::Form;
use axum::extract::State;
use axum::response::{Html, IntoResponse, Redirect, Response};
use db::users::{self, UniqueFieldError};
use domain::account::{PasswordChangeInput, ProfileInput};
use domain::password::Verification;
use domain::validation::FieldErrors;
use serde::Deserialize;

use super::auth::{hash_password, single_error, verify_password};
use crate::error::{AppError, AppResult};
use crate::extract::{AdminOnly, AgencyOnly, AnyMember, Member};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render};

const PAGE_TITLE: &str = "Profil Saya";
const PROFILE_SAVED: &str = "Profil berhasil diperbarui.";
const PASSWORD_SAVED: &str = "Kata sandi berhasil diubah.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shell {
    Public,
    Panel,
}

#[derive(Debug, Clone, Copy)]
struct Target {
    shell: Shell,
    action: &'static str,
}

const PUBLIC: Target = Target {
    shell: Shell::Public,
    action: "/profil",
};
const AGENCY: Target = Target {
    shell: Shell::Panel,
    action: "/agency/profile",
};
const ADMIN: Target = Target {
    shell: Shell::Panel,
    action: "/admin/profile",
};

#[derive(Debug, Default, Clone, Deserialize)]
pub struct ProfileForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    address: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct PasswordForm {
    #[serde(default)]
    current_password: String,
    #[serde(default)]
    new_password: String,
    #[serde(default)]
    new_password_confirmation: String,
}

#[derive(Template)]
#[template(path = "profile/public.html")]
struct PublicProfilePage {
    ctx: PageContext,
    form: ProfileForm,
    errors: FieldErrors,
    password_errors: FieldErrors,
    action: &'static str,
}

#[derive(Template)]
#[template(path = "profile/panel.html")]
struct PanelProfilePage {
    ctx: PageContext,
    form: ProfileForm,
    errors: FieldErrors,
    password_errors: FieldErrors,
    action: &'static str,
}

struct ProfileView {
    form: ProfileForm,
    errors: FieldErrors,
    password_errors: FieldErrors,
}

pub async fn show_public(
    State(state): State<AppState>,
    member: Member<AnyMember>,
) -> AppResult<Html<String>> {
    show(&state, &member, PUBLIC).await
}

pub async fn show_agency(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
) -> AppResult<Html<String>> {
    show(&state, &member, AGENCY).await
}

pub async fn show_admin(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
) -> AppResult<Html<String>> {
    show(&state, &member, ADMIN).await
}

pub async fn update_public(
    State(state): State<AppState>,
    member: Member<AnyMember>,
    Form(form): Form<ProfileForm>,
) -> AppResult<Response> {
    update(&state, &member, PUBLIC, form).await
}

pub async fn update_agency(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Form(form): Form<ProfileForm>,
) -> AppResult<Response> {
    update(&state, &member, AGENCY, form).await
}

pub async fn update_admin(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Form(form): Form<ProfileForm>,
) -> AppResult<Response> {
    update(&state, &member, ADMIN, form).await
}

pub async fn change_password_public(
    State(state): State<AppState>,
    member: Member<AnyMember>,
    Form(form): Form<PasswordForm>,
) -> AppResult<Response> {
    change_password(&state, &member, PUBLIC, form).await
}

pub async fn change_password_agency(
    State(state): State<AppState>,
    member: Member<AgencyOnly>,
    Form(form): Form<PasswordForm>,
) -> AppResult<Response> {
    change_password(&state, &member, AGENCY, form).await
}

pub async fn change_password_admin(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Form(form): Form<PasswordForm>,
) -> AppResult<Response> {
    change_password(&state, &member, ADMIN, form).await
}

async fn show<A>(state: &AppState, member: &Member<A>, target: Target) -> AppResult<Html<String>> {
    let form = stored_profile(state, member.user.id).await?;
    let view = ProfileView {
        form,
        errors: FieldErrors::new(),
        password_errors: FieldErrors::new(),
    };
    render_profile(member, target, view).await
}

async fn update<A>(
    state: &AppState,
    member: &Member<A>,
    target: Target,
    form: ProfileForm,
) -> AppResult<Response> {
    let input = ProfileInput {
        name: form.name.clone(),
        email: form.email.clone(),
        phone: form.phone.clone(),
        address: form.address.clone(),
    };
    let update = match input.validate() {
        Ok(update) => update,
        Err(errors) => return profile_failed(member, target, form, errors).await,
    };
    match users::update_profile(&state.pool, member.user.id, &update).await {
        Ok(()) => {}
        Err(UniqueFieldError::EmailTaken) => {
            return profile_failed(
                member,
                target,
                form,
                single_error("email", "Email ini sudah terdaftar"),
            )
            .await;
        }
        Err(UniqueFieldError::PhoneTaken) => {
            return profile_failed(
                member,
                target,
                form,
                single_error("phone", "Nomor telepon sudah terdaftar"),
            )
            .await;
        }
        Err(UniqueFieldError::Db(error)) => return Err(error.into()),
    }
    session::flash(member.session(), FlashKind::Success, PROFILE_SAVED).await?;
    Ok(Redirect::to(target.action).into_response())
}

async fn change_password<A>(
    state: &AppState,
    member: &Member<A>,
    target: Target,
    form: PasswordForm,
) -> AppResult<Response> {
    let input = PasswordChangeInput {
        current_password: form.current_password,
        new_password: form.new_password,
        new_password_confirmation: form.new_password_confirmation,
    };
    if let Err(errors) = input.validate() {
        return password_failed(state, member, target, errors).await;
    }
    let stored = users::find_password_hash(&state.pool, member.user.id)
        .await?
        .ok_or(AppError::MissingUser)?;
    if verify_password(input.current_password.clone(), stored).await? == Verification::Invalid {
        let errors = single_error("current_password", "Kata sandi saat ini tidak cocok");
        return password_failed(state, member, target, errors).await;
    }
    let new_hash = hash_password(input.new_password).await?;
    let version = users::update_password_hash(&state.pool, member.user.id, &new_hash).await?;
    member.session().cycle_id().await?;
    session::set_auth_version(member.session(), version).await?;
    session::flash(member.session(), FlashKind::Success, PASSWORD_SAVED).await?;
    Ok(Redirect::to(target.action).into_response())
}

async fn profile_failed<A>(
    member: &Member<A>,
    target: Target,
    form: ProfileForm,
    errors: FieldErrors,
) -> AppResult<Response> {
    let view = ProfileView {
        form,
        errors,
        password_errors: FieldErrors::new(),
    };
    Ok(render_profile(member, target, view).await?.into_response())
}

async fn password_failed<A>(
    state: &AppState,
    member: &Member<A>,
    target: Target,
    password_errors: FieldErrors,
) -> AppResult<Response> {
    let view = ProfileView {
        form: stored_profile(state, member.user.id).await?,
        errors: FieldErrors::new(),
        password_errors,
    };
    Ok(render_profile(member, target, view).await?.into_response())
}

async fn stored_profile(state: &AppState, user_id: i64) -> AppResult<ProfileForm> {
    let profile = users::find_profile(&state.pool, user_id)
        .await?
        .ok_or(AppError::MissingUser)?;
    Ok(ProfileForm {
        name: profile.name,
        email: profile.email,
        phone: profile.phone,
        address: profile.address.unwrap_or_default(),
    })
}

async fn render_profile<A>(
    member: &Member<A>,
    target: Target,
    view: ProfileView,
) -> AppResult<Html<String>> {
    let ctx = member.page(PAGE_TITLE).await?;
    match target.shell {
        Shell::Public => render(&PublicProfilePage {
            ctx,
            form: view.form,
            errors: view.errors,
            password_errors: view.password_errors,
            action: target.action,
        }),
        Shell::Panel => render(&PanelProfilePage {
            ctx,
            form: view.form,
            errors: view.errors,
            password_errors: view.password_errors,
            action: target.action,
        }),
    }
}
