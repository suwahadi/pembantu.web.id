use std::sync::Arc;

use askama::Template;
use axum::response::Html;
use db::users::SessionUser;
use domain::role::{Role, primary_role};

use crate::error::AppResult;
use crate::session::Flash;

pub const APP_NAME: &str = "Pembantu.web.id";

#[derive(Debug, Clone)]
pub struct NavUser {
    pub name: String,
    pub email: String,
    pub roles: Vec<Role>,
}

impl NavUser {
    pub fn from_session_user(user: &SessionUser) -> Self {
        Self {
            name: user.name.clone(),
            email: user.email.clone(),
            roles: user.roles.clone(),
        }
    }

    pub fn primary_role(&self) -> Role {
        primary_role(&self.roles).unwrap_or(Role::Visitor)
    }

    pub fn home_path(&self) -> &'static str {
        self.primary_role().home_path()
    }

    pub fn role_label(&self) -> &'static str {
        self.primary_role().label()
    }

    pub fn has_role(&self, code: &str) -> bool {
        self.roles.iter().any(|role| role.code() == code)
    }

    pub fn initial(&self) -> String {
        self.name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default()
    }

    pub fn profile_path(&self) -> &'static str {
        match self.primary_role() {
            Role::Admin => "/admin/profile",
            Role::Agency => "/agency/profile",
            Role::Visitor => "/profil",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PageContext {
    pub title: String,
    pub app_name: String,
    pub site: Arc<crate::settings::SiteInfo>,
    pub meta_override: Option<String>,
    pub user: Option<NavUser>,
    pub flash: Option<Flash>,
    pub asset_version: Arc<str>,
    pub current_path: String,
    pub unread_notifications: i64,
    pub needs_email_verification: bool,
}

impl PageContext {
    pub fn home_title(&self) -> String {
        if self.site.seo.title.is_empty() || self.site.seo.title == self.app_name {
            self.app_name.clone()
        } else {
            self.site.seo.title.clone()
        }
    }

    pub fn meta_description(&self) -> &str {
        self.meta_override
            .as_deref()
            .unwrap_or(&self.site.seo.description)
    }

    pub fn canonical_url(&self) -> String {
        self.site.absolute_url(&self.current_path)
    }

    pub fn share_image(&self) -> Option<String> {
        self.site
            .seo
            .image
            .as_deref()
            .map(|path| self.site.absolute_url(&format!("/media/{path}")))
    }

    pub fn full_title(&self) -> String {
        if self.title.is_empty() {
            self.home_title()
        } else {
            format!("{} | {}", self.title, self.app_name)
        }
    }

    pub fn is_current(&self, path: &str) -> bool {
        self.current_path == path
    }

    pub fn is_section(&self, prefix: &str) -> bool {
        self.current_path == prefix || self.current_path.starts_with(&format!("{prefix}/"))
    }
}

pub fn render<T: Template>(template: &T) -> AppResult<Html<String>> {
    Ok(Html(template.render()?))
}

const JAKARTA_OFFSET_SECONDS: i32 = 7 * 3600;

pub fn today_in_jakarta() -> chrono::NaiveDate {
    let now = chrono::Utc::now();
    match chrono::FixedOffset::east_opt(JAKARTA_OFFSET_SECONDS) {
        Some(offset) => now.with_timezone(&offset).date_naive(),
        None => now.date_naive(),
    }
}
