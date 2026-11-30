use askama::Template;
use axum::Form;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use db::admin::{self, UserFilter, UserRow};
use db::users::UniqueFieldError;
use domain::account::{AdminUserInput, AdminUserMode, UserStatus};
use domain::role::Role;
use domain::validation::FieldErrors;
use serde::Deserialize;

use super::auth::{hash_password, single_error};
use crate::error::{AppResult, StatusPage};
use crate::extract::{AdminOnly, Member};
use crate::pager::{Pager, page_request};
use crate::session::{self, FlashKind};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Debug, Default, Deserialize)]
pub struct UserQuery {
    #[serde(default)]
    role: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    page: String,
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct UserForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    role_admin: Option<String>,
    #[serde(default)]
    role_agency: Option<String>,
    #[serde(default)]
    role_visitor: Option<String>,
    #[serde(default)]
    status: String,
}

impl UserForm {
    pub fn has_role(&self, role: &Role) -> bool {
        match role {
            Role::Admin => self.role_admin.is_some(),
            Role::Agency => self.role_agency.is_some(),
            Role::Visitor => self.role_visitor.is_some(),
        }
    }

    fn roles(&self) -> Vec<String> {
        Role::ALL
            .iter()
            .filter(|role| self.has_role(role))
            .map(|role| role.code().to_owned())
            .collect()
    }

    fn with_roles(mut self, roles: &[String]) -> Self {
        let flag = |role: Role| {
            roles
                .iter()
                .any(|code| code == role.code())
                .then(|| "1".to_owned())
        };
        self.role_admin = flag(Role::Admin);
        self.role_agency = flag(Role::Agency);
        self.role_visitor = flag(Role::Visitor);
        self
    }

    pub fn is_inactive(&self) -> bool {
        self.status == UserStatus::Inactive.code()
    }

    fn from_row(row: &UserRow) -> Self {
        Self {
            name: row.name.clone(),
            email: row.email.clone(),
            phone: row.phone.clone(),
            status: row.status.clone(),
            ..Self::default()
        }
        .with_roles(&row.roles)
    }

    fn input(&self) -> AdminUserInput {
        AdminUserInput {
            name: self.name.clone(),
            email: self.email.clone(),
            phone: self.phone.clone(),
            password: self.password.clone(),
            roles: self.roles(),
            status: self.status.clone(),
        }
    }
}

#[derive(Template)]
#[template(path = "admin/users.html")]
struct UsersPage {
    ctx: PageContext,
    users: Vec<UserRow>,
    pager: Pager,
    roles: [Role; 3],
    query: UserQuery,
}

#[derive(Template)]
#[template(path = "admin/user_form.html")]
struct UserFormPage {
    ctx: PageContext,
    form: UserForm,
    errors: FieldErrors,
    roles: [Role; 3],
    action: String,
    is_create: bool,
}

pub async fn index(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Query(query): Query<UserQuery>,
) -> AppResult<Response> {
    let filter = UserFilter {
        role: query.role.parse().ok(),
        status: UserStatus::from_code(&query.status),
        search: Some(query.q.trim().to_owned()).filter(|value| !value.is_empty()),
    };
    let users = admin::list_users(&state.pool, &filter, page_request(&query.page)).await?;
    let pager = Pager::new(
        &users,
        "/admin/users",
        &[
            ("role", &query.role),
            ("status", &query.status),
            ("q", &query.q),
        ],
    );
    let page = UsersPage {
        ctx: member.page("Pengguna").await?,
        users: users.items,
        pager,
        roles: Role::ALL,
        query,
    };
    Ok(render(&page)?.into_response())
}

pub async fn new(member: Member<AdminOnly>) -> AppResult<Response> {
    let form = UserForm {
        status: UserStatus::Active.code().to_owned(),
        ..UserForm::default()
    }
    .with_roles(&[Role::Visitor.code().to_owned()]);
    render_form(&member, form, FieldErrors::new(), None).await
}

pub async fn create(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Form(form): Form<UserForm>,
) -> AppResult<Response> {
    let draft = match form.input().validate(AdminUserMode::Create) {
        Ok(draft) => draft,
        Err(errors) => return render_form(&member, form, errors, None).await,
    };
    let password_hash = hash_password(draft.password.clone().unwrap_or_default()).await?;
    match admin::create_user(&state.pool, member.user.id, &draft, &password_hash).await {
        Ok(_) => {
            session::flash(
                member.session(),
                FlashKind::Success,
                "Pengguna berhasil dibuat.",
            )
            .await?;
            Ok(Redirect::to("/admin/users").into_response())
        }
        Err(error) => unique_failure(&member, form, error, None).await,
    }
}

pub async fn edit(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let Some(user) = admin::find_user(&state.pool, id).await? else {
        return Ok(StatusPage::not_found().into_response());
    };
    render_form(
        &member,
        UserForm::from_row(&user),
        FieldErrors::new(),
        Some(id),
    )
    .await
}

pub async fn update(
    State(state): State<AppState>,
    member: Member<AdminOnly>,
    Path(id): Path<i64>,
    Form(form): Form<UserForm>,
) -> AppResult<Response> {
    if admin::find_user(&state.pool, id).await?.is_none() {
        return Ok(StatusPage::not_found().into_response());
    }
    let mode = AdminUserMode::Edit {
        editing_self: id == member.user.id,
    };
    let draft = match form.input().validate(mode) {
        Ok(draft) => draft,
        Err(errors) => return render_form(&member, form, errors, Some(id)).await,
    };
    let password_hash = match &draft.password {
        Some(password) => Some(hash_password(password.clone()).await?),
        None => None,
    };
    match admin::update_user(
        &state.pool,
        member.user.id,
        id,
        &draft,
        password_hash.as_deref(),
    )
    .await
    {
        Ok(()) => {
            session::flash(
                member.session(),
                FlashKind::Success,
                "Data pengguna diperbarui.",
            )
            .await?;
            Ok(Redirect::to("/admin/users").into_response())
        }
        Err(error) => unique_failure(&member, form, error, Some(id)).await,
    }
}

async fn unique_failure(
    member: &Member<AdminOnly>,
    form: UserForm,
    error: UniqueFieldError,
    id: Option<i64>,
) -> AppResult<Response> {
    let errors = match error {
        UniqueFieldError::EmailTaken => single_error("email", "Email ini sudah terdaftar"),
        UniqueFieldError::PhoneTaken => single_error("phone", "Nomor telepon sudah terdaftar"),
        UniqueFieldError::Db(error) => return Err(error.into()),
    };
    render_form(member, form, errors, id).await
}

async fn render_form(
    member: &Member<AdminOnly>,
    mut form: UserForm,
    errors: FieldErrors,
    id: Option<i64>,
) -> AppResult<Response> {
    form.password = String::new();
    let page = UserFormPage {
        ctx: member
            .page(if id.is_some() {
                "Ubah Pengguna"
            } else {
                "Tambah Pengguna"
            })
            .await?,
        form,
        errors,
        roles: Role::ALL,
        action: id.map_or_else(
            || "/admin/users/create".to_owned(),
            |id| format!("/admin/users/{id}/edit"),
        ),
        is_create: id.is_none(),
    };
    Ok(render(&page)?.into_response())
}
