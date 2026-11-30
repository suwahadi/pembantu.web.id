use std::marker::PhantomData;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::Method;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Redirect, Response};
use db::users::{self, SessionUser};
use domain::role::Role;
use tower_sessions::Session;

use crate::error::{AppError, AppResult, StatusPage};
use crate::session;
use crate::state::AppState;
use crate::views::{NavUser, PageContext};

const FORWARDED_FOR: &str = "x-forwarded-for";
const UNKNOWN_IP: &str = "unknown";

#[derive(Debug)]
pub enum Rejection {
    Login,
    Forbidden,
    Internal(AppError),
}

impl From<AppError> for Rejection {
    fn from(error: AppError) -> Self {
        Self::Internal(error)
    }
}

impl IntoResponse for Rejection {
    fn into_response(self) -> Response {
        match self {
            Rejection::Login => Redirect::to("/login").into_response(),
            Rejection::Forbidden => StatusPage::forbidden().into_response(),
            Rejection::Internal(error) => error.into_response(),
        }
    }
}

#[derive(Debug, Clone)]
struct RequestInfo {
    session: Session,
    asset_version: Arc<str>,
    path: String,
    pool: db::PgPool,
    site: Arc<crate::settings::SiteInfo>,
    email_active: bool,
}

impl RequestInfo {
    async fn extract(parts: &mut Parts, state: &AppState) -> Result<Self, Rejection> {
        let session = Session::from_request_parts(parts, state)
            .await
            .map_err(|_| Rejection::Internal(AppError::MissingSession))?;
        Ok(Self {
            session,
            asset_version: Arc::clone(&state.asset_version),
            path: parts.uri.path().to_owned(),
            pool: state.pool.clone(),
            site: state.site(),
            email_active: state.email().is_active(),
        })
    }

    async fn page(&self, title: &str, user: Option<&SessionUser>) -> AppResult<PageContext> {
        let unread_notifications = match user {
            Some(user) => db::notifications::unread_count(&self.pool, user.id).await?,
            None => 0,
        };
        Ok(PageContext {
            unread_notifications,
            title: title.to_owned(),
            app_name: self.site.name.clone(),
            site: Arc::clone(&self.site),
            meta_override: None,
            user: user.map(NavUser::from_session_user),
            flash: session::take_flash(&self.session).await?,
            asset_version: Arc::clone(&self.asset_version),
            current_path: self.path.clone(),
            needs_email_verification: self.email_active
                && user.is_some_and(|user| !user.email_verified),
        })
    }
}

async fn load_user(info: &RequestInfo, state: &AppState) -> AppResult<Option<SessionUser>> {
    let Some(user_id) = session::current_user_id(&info.session).await? else {
        return Ok(None);
    };
    let stored_version = session::auth_version(&info.session).await?;
    let user = users::find_session_user(&state.pool, user_id)
        .await?
        .filter(|user| user.auth_version == stored_version);
    if user.is_none() {
        session::log_out(&info.session).await?;
    }
    Ok(user)
}

#[derive(Debug, Clone)]
pub struct Viewer {
    info: RequestInfo,
    pub user: Option<SessionUser>,
}

impl Viewer {
    pub fn session(&self) -> &Session {
        &self.info.session
    }

    pub async fn page(&self, title: &str) -> AppResult<PageContext> {
        self.info.page(title, self.user.as_ref()).await
    }
}

impl FromRequestParts<AppState> for Viewer {
    type Rejection = Rejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let info = RequestInfo::extract(parts, state).await?;
        let user = load_user(&info, state).await?;
        Ok(Self { info, user })
    }
}

pub trait Access {
    fn allows(roles: &[Role]) -> bool;
}

#[derive(Debug, Clone, Copy)]
pub struct AnyMember;

#[derive(Debug, Clone, Copy)]
pub struct AdminOnly;

#[derive(Debug, Clone, Copy)]
pub struct AgencyOnly;

#[derive(Debug, Clone, Copy)]
pub struct VisitorOnly;

impl Access for AnyMember {
    fn allows(_roles: &[Role]) -> bool {
        true
    }
}

impl Access for AdminOnly {
    fn allows(roles: &[Role]) -> bool {
        roles.contains(&Role::Admin)
    }
}

impl Access for AgencyOnly {
    fn allows(roles: &[Role]) -> bool {
        roles.contains(&Role::Agency)
    }
}

impl Access for VisitorOnly {
    fn allows(roles: &[Role]) -> bool {
        roles.contains(&Role::Visitor)
    }
}

#[derive(Debug, Clone)]
pub struct Member<A> {
    info: RequestInfo,
    pub user: SessionUser,
    access: PhantomData<A>,
}

impl<A> Member<A> {
    pub fn session(&self) -> &Session {
        &self.info.session
    }

    pub async fn page(&self, title: &str) -> AppResult<PageContext> {
        self.info.page(title, Some(&self.user)).await
    }
}

impl<A: Access + Send + Sync> FromRequestParts<AppState> for Member<A> {
    type Rejection = Rejection;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let info = RequestInfo::extract(parts, state).await?;
        let Some(user) = load_user(&info, state).await? else {
            if parts.method == Method::GET {
                let target = parts
                    .uri
                    .path_and_query()
                    .map_or("/", |value| value.as_str());
                session::remember_intended(&info.session, target).await?;
            }
            return Err(Rejection::Login);
        };
        if !A::allows(&user.roles) {
            return Err(Rejection::Forbidden);
        }
        Ok(Self {
            info,
            user,
            access: PhantomData,
        })
    }
}

#[derive(Debug, Clone)]
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let forwarded = state
            .config
            .trust_proxy
            .then(|| forwarded_ip(parts))
            .flatten();
        let connected = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip().to_string());
        Ok(Self(
            forwarded
                .or(connected)
                .unwrap_or_else(|| UNKNOWN_IP.to_owned()),
        ))
    }
}

fn forwarded_ip(parts: &Parts) -> Option<String> {
    parts
        .headers
        .get(FORWARDED_FOR)?
        .to_str()
        .ok()?
        .rsplit(',')
        .next()
        .and_then(|ip| ip.trim().parse::<IpAddr>().ok())
        .map(|ip| ip.to_string())
}

const HX_TARGET: &str = "hx-target";

#[derive(Debug, Clone)]
pub struct HxTarget(pub Option<String>);

impl HxTarget {
    pub fn is(&self, id: &str) -> bool {
        self.0.as_deref() == Some(id)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for HxTarget {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let target = parts
            .headers
            .get(HX_TARGET)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        Ok(Self(target))
    }
}
