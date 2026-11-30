mod account;
mod admin;
mod admin_content;
mod admin_orders;
mod admin_reports;
mod admin_settings;
mod admin_users;
mod agency;
mod agency_orders;
mod auth;
mod banks;
mod catalog;
mod checkout;
mod contracts;
mod dashboard;
mod disputes;
mod health;
mod home;
mod media;
pub(crate) mod notifications;
mod onboarding;
mod orders;
mod pages;
mod profile;
mod seo;
mod transfers;
mod wallet;
mod webhook;

use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::routing::{get, post};
use tower::ServiceBuilder;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::csrf::CsrfLayer;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tower_sessions::cookie::SameSite;
use tower_sessions::{Expiry, SessionManagerLayer};
use tower_sessions_sqlx_store::PostgresStore;

use crate::error::{AppResult, StatusPage};
use crate::extract::Member;
use crate::session::{self, FlashKind};
use crate::state::AppState;

const SESSION_COOKIE: &str = "pembantu_session";
const SESSION_SCHEMA: &str = "public";
const SESSION_TABLE: &str = "sessions";
const UPLOAD_LIMIT_BYTES: usize = 11 * 1024 * 1024;
const EVIDENCE_LIMIT_BYTES: usize = 26 * 1024 * 1024;
const PROOF_LIMIT_BYTES: usize = 6 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; img-src 'self' data: https://api.midtrans.com https://api.sandbox.midtrans.com; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-eval'; form-action 'self'; frame-ancestors 'none'; base-uri 'self'";
const STATIC_CACHE_CONTROL: &str = "public, max-age=31536000, immutable";
const HSTS: &str = "max-age=31536000; includeSubDomains";

#[derive(Debug, thiserror::Error)]
#[error("konfigurasi session store tidak valid: {0}")]
pub struct SessionStoreError(String);

pub fn session_store(pool: db::PgPool) -> Result<PostgresStore, SessionStoreError> {
    PostgresStore::new(pool)
        .with_schema_name(SESSION_SCHEMA)
        .and_then(|store| store.with_table_name(SESSION_TABLE))
        .map_err(SessionStoreError)
}

pub fn build_router(state: AppState, store: PostgresStore) -> Router {
    let session_layer = session_layer(&state, store);
    let static_files = ServiceBuilder::new()
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static(STATIC_CACHE_CONTROL),
        ))
        .service(ServeDir::new(&state.config.static_dir));
    let hsts = state.config.is_production().then(|| {
        SetResponseHeaderLayer::if_not_present(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static(HSTS),
        )
    });

    Router::new()
        .merge(page_routes())
        .route("/api/health", get(health::check))
        .route("/robots.txt", get(seo::robots))
        .route("/sitemap.xml", get(seo::sitemap))
        .route(
            "/api/payment/midtrans/notification",
            post(webhook::midtrans_notification),
        )
        .route(
            "/api/payment/notification",
            post(webhook::midtrans_notification),
        )
        .nest_service("/static", static_files)
        .fallback(not_found)
        .layer(session_layer)
        .layer(CsrfLayer::new())
        .layer(header_layer(
            header::CONTENT_SECURITY_POLICY,
            CONTENT_SECURITY_POLICY,
        ))
        .layer(header_layer(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(header_layer(header::X_FRAME_OPTIONS, "DENY"))
        .layer(header_layer(
            header::REFERRER_POLICY,
            "strict-origin-when-cross-origin",
        ))
        .layer(tower::util::option_layer(hsts))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(CatchPanicLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn page_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(home::index))
        .route("/cari", get(catalog::search))
        .route("/search", get(catalog::legacy_search))
        .route("/worker/{public_id}", get(catalog::worker))
        .route("/media/workers/{file}", get(catalog::worker_photo))
        .route("/media/{folder}/{file}", get(media::public_file))
        .route("/about-us", get(pages::about))
        .route("/terms-and-conditions", get(pages::terms))
        .route("/privacy-policy", get(pages::privacy))
        .route("/cancellation-refund-policy", get(pages::refund))
        .route("/contact", get(pages::contact))
        .route("/faq", get(pages::faq))
        .route("/testimonials", get(pages::testimonials))
        .route("/pages/{slug}", get(pages::custom))
        .route("/admin/settings", get(admin_settings::show))
        .route(
            "/admin/settings/email/test",
            post(admin_settings::send_test_email),
        )
        .route(
            "/admin/settings/email/preview/{kind}",
            get(admin_settings::preview_email),
        )
        .route(
            "/admin/settings/email/catalog",
            get(admin_settings::email_catalog),
        )
        .route(
            "/admin/settings/home/preview",
            post(admin_settings::preview_hero),
        )
        .route(
            "/admin/settings/email/kinds",
            post(admin_settings::save_email_kinds),
        )
        .route(
            "/admin/settings/email/preview/notification/{kind}/{role}",
            get(admin_settings::preview_notification_email),
        )
        .route(
            "/admin/settings/{tab}",
            post(admin_settings::save).layer(DefaultBodyLimit::max(UPLOAD_LIMIT_BYTES * 3)),
        )
        .route("/admin/content/preview", post(admin_content::preview))
        .route("/admin/pages", get(admin_content::pages_index))
        .route(
            "/admin/pages/new",
            get(admin_content::page_new).post(admin_content::page_create),
        )
        .route(
            "/admin/pages/{id}",
            get(admin_content::page_edit).post(admin_content::page_update),
        )
        .route("/admin/pages/{id}/delete", post(admin_content::page_delete))
        .route("/admin/faqs", get(admin_content::faqs_index))
        .route(
            "/admin/faqs/new",
            get(admin_content::faq_new).post(admin_content::faq_create),
        )
        .route(
            "/admin/faqs/{id}",
            get(admin_content::faq_edit).post(admin_content::faq_update),
        )
        .route("/admin/faqs/{id}/delete", post(admin_content::faq_delete))
        .route(
            "/admin/testimonials",
            get(admin_content::testimonials_index),
        )
        .route(
            "/admin/testimonials/new",
            get(admin_content::testimonial_new)
                .post(admin_content::testimonial_create)
                .layer(DefaultBodyLimit::max(UPLOAD_LIMIT_BYTES)),
        )
        .route(
            "/admin/testimonials/{id}",
            get(admin_content::testimonial_edit)
                .post(admin_content::testimonial_update)
                .layer(DefaultBodyLimit::max(UPLOAD_LIMIT_BYTES)),
        )
        .route(
            "/admin/testimonials/{id}/delete",
            post(admin_content::testimonial_delete),
        )
        .route("/login", get(auth::login_form).post(auth::login))
        .route("/register", get(auth::register_form).post(auth::register))
        .route("/logout", post(auth::logout))
        .route(
            "/forgot-password",
            get(account::forgot_form).post(account::forgot_submit),
        )
        .route(
            "/reset-password/{token}",
            get(account::reset_form).post(account::reset_submit),
        )
        .route("/verify-email/resend", post(account::resend_verification))
        .route("/verify-email/{token}", get(account::verify_email))
        .route(
            "/onboarding",
            get(onboarding::show).post(onboarding::complete),
        )
        .route(
            "/profil",
            get(profile::show_public).post(profile::update_public),
        )
        .route("/profil/password", post(profile::change_password_public))
        .route(
            "/checkout/{public_id}",
            get(checkout::start).post(checkout::submit),
        )
        .route("/pesanan", get(orders::index))
        .route("/pesanan/{code}", get(orders::show))
        .route("/pesanan/{code}/cancel", post(orders::cancel))
        .route("/pesanan/{code}/confirm", post(orders::confirm))
        .route(
            "/pesanan/{code}/dispute",
            get(orders::dispute_form)
                .post(orders::dispute_submit)
                .layer(DefaultBodyLimit::max(EVIDENCE_LIMIT_BYTES)),
        )
        .route("/media/private/{folder}/{file}", get(media::private_file))
        .route("/notifikasi", get(notifications::index))
        .route("/wallet-ledger", get(wallet::visitor))
        .route("/agency/wallet-ledger", get(wallet::agency))
        .route("/agency/orders", get(agency_orders::index))
        .route("/agency/orders/{code}", get(agency_orders::show))
        .route("/agency/orders/{code}/start", post(agency_orders::start))
        .route("/agency/orders/{code}/finish", post(agency_orders::finish))
        .route("/admin/users", get(admin_users::index))
        .route(
            "/admin/users/create",
            get(admin_users::new).post(admin_users::create),
        )
        .route(
            "/admin/users/{id}/edit",
            get(admin_users::edit).post(admin_users::update),
        )
        .route(
            "/admin/users/{id}/verify-email",
            post(admin_users::verify_email),
        )
        .route("/admin/orders", get(admin_orders::orders_index))
        .route("/admin/orders/export.csv", get(admin_orders::orders_export))
        .route("/admin/orders/{code}", get(admin_orders::order_show))
        .route("/admin/payments", get(admin_orders::payments_index))
        .route(
            "/admin/payments/export.csv",
            get(admin_orders::payments_export),
        )
        .route("/admin/payments/{code}", get(admin_orders::payment_show))
        .route(
            "/admin/payments/{code}/check",
            post(admin_orders::payment_check),
        )
        .route("/admin/escrow", get(admin_orders::escrow_index))
        .route("/admin/wallet-ledger", get(admin_reports::ledger))
        .route(
            "/admin/wallet-ledger/export.csv",
            get(admin_reports::ledger_export),
        )
        .route("/admin/audit-logs", get(admin_reports::audit))
        .route(
            "/admin/audit-logs/export.csv",
            get(admin_reports::audit_export),
        )
        .route("/admin/disputes", get(disputes::index))
        .route("/admin/disputes/{id}", get(disputes::show))
        .route(
            "/admin/disputes/{id}/investigate",
            post(disputes::investigate),
        )
        .route("/admin/disputes/{id}/decide", post(disputes::decide))
        .route("/admin/refunds", get(transfers::refunds))
        .route("/admin/refunds/export.csv", get(transfers::refunds_export))
        .route(
            "/admin/refunds/{id}/process",
            post(transfers::process_refund),
        )
        .route(
            "/admin/refunds/{id}/paid",
            post(transfers::pay_refund).layer(DefaultBodyLimit::max(PROOF_LIMIT_BYTES)),
        )
        .route("/admin/refunds/{id}/cancel", post(transfers::cancel_refund))
        .route("/admin/payouts", get(transfers::payouts))
        .route("/admin/payouts/export.csv", get(transfers::payouts_export))
        .route(
            "/admin/payouts/{id}/process",
            post(transfers::process_payout),
        )
        .route(
            "/admin/payouts/{id}/paid",
            post(transfers::pay_payout).layer(DefaultBodyLimit::max(PROOF_LIMIT_BYTES)),
        )
        .route("/admin/payouts/{id}/failed", post(transfers::fail_payout))
        .route("/admin/payouts/{id}/retry", post(transfers::retry_payout))
        .route(
            "/pembayaran/{code}",
            get(orders::payment).post(orders::charge),
        )
        .route("/pembayaran/{code}/status", get(orders::payment_status))
        .route("/pembayaran/{code}/refresh", post(orders::refresh))
        .route(
            "/rekening-bank",
            get(banks::visitor_index).post(banks::visitor_create),
        )
        .route("/rekening-bank/{id}/primary", post(banks::visitor_primary))
        .route("/rekening-bank/{id}/delete", post(banks::visitor_delete))
        .route("/agency", get(dashboard::agency))
        .route("/agency/contracts", get(contracts::index))
        .route(
            "/agency/contracts/{contract_no}/sign",
            post(contracts::sign),
        )
        .route(
            "/agency/contracts/{contract_no}/reject",
            post(contracts::reject),
        )
        .route(
            "/agency/company",
            get(agency::company).post(agency::update_company),
        )
        .route("/agency/workers", get(agency::workers_index))
        .route(
            "/agency/workers/create",
            get(agency::new_worker)
                .post(agency::create_worker)
                .layer(DefaultBodyLimit::max(UPLOAD_LIMIT_BYTES)),
        )
        .route(
            "/agency/workers/{public_id}/edit",
            get(agency::edit_worker)
                .post(agency::update_worker)
                .layer(DefaultBodyLimit::max(UPLOAD_LIMIT_BYTES)),
        )
        .route(
            "/agency/workers/{public_id}/photo/delete",
            post(agency::remove_worker_photo),
        )
        .route(
            "/agency/bank-accounts",
            get(banks::agency_index).post(banks::agency_create),
        )
        .route(
            "/agency/bank-accounts/{id}/primary",
            post(banks::agency_primary),
        )
        .route(
            "/agency/bank-accounts/{id}/delete",
            post(banks::agency_delete),
        )
        .route(
            "/agency/profile",
            get(profile::show_agency).post(profile::update_agency),
        )
        .route(
            "/agency/profile/password",
            post(profile::change_password_agency),
        )
        .route("/admin", get(dashboard::admin))
        .route("/admin/agencies", get(admin::agencies_index))
        .route("/admin/agencies/{id}/review", post(admin::review_agency))
        .route("/admin/workers", get(admin::workers_index))
        .route("/admin/workers/{public_id}", get(admin::worker_detail))
        .route(
            "/admin/workers/{public_id}/review",
            post(admin::review_worker),
        )
        .route("/admin/bank-accounts", get(admin::bank_accounts_index))
        .route(
            "/admin/bank-accounts/{id}/review",
            post(admin::review_bank_account),
        )
        .route(
            "/admin/profile",
            get(profile::show_admin).post(profile::update_admin),
        )
        .route(
            "/admin/profile/password",
            post(profile::change_password_admin),
        )
}

fn session_layer(state: &AppState, store: PostgresStore) -> SessionManagerLayer<PostgresStore> {
    let idle =
        time::Duration::try_from(state.config.session_idle).unwrap_or(time::Duration::hours(2));
    SessionManagerLayer::new(store)
        .with_name(SESSION_COOKIE)
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        .with_secure(state.config.is_production())
        .with_expiry(Expiry::OnInactivity(idle))
}

fn header_layer(name: HeaderName, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
}

async fn not_found() -> StatusPage {
    StatusPage::not_found()
}

pub(crate) async fn flash_result<A>(
    member: &Member<A>,
    result: Result<String, db::error::ActionError>,
    back: &str,
) -> AppResult<axum::response::Response> {
    use axum::response::{IntoResponse, Redirect};
    use db::error::ActionError;
    match result {
        Ok(message) => session::flash(member.session(), FlashKind::Success, message).await?,
        Err(ActionError::Rule(message)) => {
            session::flash(member.session(), FlashKind::Error, message).await?
        }
        Err(ActionError::NotFound) => return Ok(StatusPage::not_found().into_response()),
        Err(ActionError::Db(error)) => return Err(error.into()),
    }
    Ok(Redirect::to(back).into_response())
}
