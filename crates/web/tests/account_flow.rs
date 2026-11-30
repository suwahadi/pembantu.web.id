use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use testkit::{TestApp, TestResult, seed_admin_and_demo, visitor_registration};
use web::config::EmailEnv;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const VISITOR_EMAIL: &str = "budi@contoh.id";
const NEW_PASSWORD: &str = "sandiBaru123";
const TOKEN_LEN: usize = 64;

async fn brevo() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/smtp/email"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"messageId": "<uji@brevo>"})))
        .mount(&server)
        .await;
    server
}

async fn app_with_email(pool: &PgPool, server: &MockServer) -> TestResult<TestApp> {
    let api_url = server.uri();
    let app = TestApp::with_config(pool.clone(), |config| {
        config.email = EmailEnv {
            enabled: true,
            api_key: Some("xkeysib-uji".to_owned()),
            sender_name: Some("Pembantu".to_owned()),
            sender_address: Some("halo@contoh.id".to_owned()),
            reply_to: None,
            api_url_override: Some(api_url),
        };
    })
    .await?;
    seed_admin_and_demo(pool).await?;
    Ok(app)
}

async fn sent_emails(server: &MockServer, expected: usize) -> TestResult<Vec<Value>> {
    for _ in 0..50 {
        let requests = server.received_requests().await.unwrap_or_default();
        if requests.len() >= expected {
            return requests
                .iter()
                .map(|request| Ok(serde_json::from_slice(&request.body)?))
                .collect();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(format!("email ke-{expected} tidak terkirim").into())
}

fn token_from(email: &Value, route: &str) -> TestResult<String> {
    let text = email["textContent"].as_str().unwrap_or_default();
    let marker = format!("/{route}/");
    let start = text.find(&marker).ok_or("link tidak ada di email")? + marker.len();
    Ok(text
        .get(start..start + TOKEN_LEN)
        .ok_or("token terpotong")?
        .to_owned())
}

async fn register_visitor(app: &mut TestApp) -> TestResult {
    let response = app
        .post_form(
            "/register",
            &visitor_registration(VISITOR_EMAIL, "081234567890"),
        )
        .await?;
    assert_eq!(response.location(), Some("/onboarding"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn password_reset_replaces_password_and_ends_other_sessions(pool: PgPool) -> TestResult {
    let server = brevo().await;
    let mut first = app_with_email(&pool, &server).await?;
    register_visitor(&mut first).await?;
    sent_emails(&server, 1).await?;
    assert_eq!(first.get("/pesanan").await?.status, StatusCode::OK);

    let mut guest = TestApp::new_from(&first);
    let requested = guest
        .post_form("/forgot-password", &[("email", VISITOR_EMAIL)])
        .await?;
    assert!(requested.body.contains("Jika email tersebut terdaftar"));
    let emails = sent_emails(&server, 2).await?;
    let reset = emails.last().ok_or("email reset tidak ada")?;
    assert_eq!(reset["to"][0]["email"], VISITOR_EMAIL);
    let token = token_from(reset, "reset-password")?;
    let stored: String = sqlx::query_scalar(
        "SELECT token_hash FROM account_tokens WHERE purpose = 'password_reset'",
    )
    .fetch_one(&pool)
    .await?;
    assert_ne!(stored, token);

    let form = guest.get(&format!("/reset-password/{token}")).await?;
    assert!(form.body.contains("Kata Sandi Baru"));
    let mismatch = guest
        .post_form(
            &format!("/reset-password/{token}"),
            &[
                ("password", NEW_PASSWORD),
                ("password_confirmation", "lainlain123"),
            ],
        )
        .await?;
    assert_eq!(mismatch.status, StatusCode::OK);
    let done = guest
        .post_form(
            &format!("/reset-password/{token}"),
            &[
                ("password", NEW_PASSWORD),
                ("password_confirmation", NEW_PASSWORD),
            ],
        )
        .await?;
    assert_eq!(done.location(), Some("/login"));

    assert_ne!(first.get("/pesanan").await?.status, StatusCode::OK);
    let reused = guest.get(&format!("/reset-password/{token}")).await?;
    assert!(reused.body.contains("Link tidak valid"));
    let mut fresh = TestApp::new_from(&first);
    assert_ne!(
        fresh.login(VISITOR_EMAIL, "rahasia123").await?.location(),
        Some("/pesanan")
    );
    let logged_in = fresh.login(VISITOR_EMAIL, NEW_PASSWORD).await?;
    assert_eq!(logged_in.status, StatusCode::SEE_OTHER);
    assert_eq!(fresh.get("/pesanan").await?.status, StatusCode::OK);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn forgot_password_does_not_reveal_accounts_and_is_rate_limited(pool: PgPool) -> TestResult {
    let server = brevo().await;
    let mut guest = app_with_email(&pool, &server).await?;
    let unknown = guest
        .post_form("/forgot-password", &[("email", "tidak-ada@contoh.id")])
        .await?;
    assert!(unknown.body.contains("Jika email tersebut terdaftar"));
    for _ in 0..5 {
        let known = guest
            .post_form("/forgot-password", &[("email", testkit::DEMO_AGENCY_EMAIL)])
            .await?;
        assert!(known.body.contains("Jika email tersebut terdaftar"));
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sent_emails(&server, 3).await?.len(), 3);
    let tokens: i64 =
        sqlx::query_scalar("SELECT count(*) FROM account_tokens WHERE used_at IS NULL")
            .fetch_one(&pool)
            .await?;
    assert_eq!(tokens, 1);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn expired_reset_links_are_rejected(pool: PgPool) -> TestResult {
    let server = brevo().await;
    let mut guest = app_with_email(&pool, &server).await?;
    guest
        .post_form("/forgot-password", &[("email", testkit::DEMO_AGENCY_EMAIL)])
        .await?;
    let token = token_from(&sent_emails(&server, 1).await?[0], "reset-password")?;
    sqlx::query("UPDATE account_tokens SET expires_at = now() - interval '1 minute'")
        .execute(&pool)
        .await?;
    let page = guest.get(&format!("/reset-password/{token}")).await?;
    assert!(page.body.contains("Link tidak valid"));
    let attempt = guest
        .post_form(
            &format!("/reset-password/{token}"),
            &[
                ("password", NEW_PASSWORD),
                ("password_confirmation", NEW_PASSWORD),
            ],
        )
        .await?;
    assert!(attempt.body.contains("Link tidak valid"));
    assert_eq!(
        guest.get("/reset-password/bukan-token").await?.status,
        StatusCode::OK
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn unverified_visitors_cannot_checkout_until_email_is_verified(pool: PgPool) -> TestResult {
    let server = brevo().await;
    let mut visitor = app_with_email(&pool, &server).await?;
    register_visitor(&mut visitor).await?;
    let welcome = &sent_emails(&server, 1).await?[0];
    let token = token_from(welcome, "verify-email")?;
    let public_id: String =
        sqlx::query_scalar("SELECT public_id FROM workers WHERE name = 'Siti Aminah'")
            .fetch_one(&pool)
            .await?;

    let blocked = visitor.get(&format!("/checkout/{public_id}")).await?;
    assert_eq!(
        blocked.location(),
        Some(format!("/worker/{public_id}").as_str())
    );
    let worker_page = visitor.get(&format!("/worker/{public_id}")).await?;
    assert!(
        worker_page
            .body
            .contains("Verifikasi email Anda terlebih dahulu")
    );
    assert!(worker_page.body.contains("Kirim ulang link"));

    let verified = visitor.get(&format!("/verify-email/{token}")).await?;
    assert_eq!(verified.location(), Some("/"));
    assert!(
        visitor
            .get("/")
            .await?
            .body
            .contains("Email berhasil diverifikasi")
    );
    let allowed = visitor.get(&format!("/checkout/{public_id}")).await?;
    assert_eq!(allowed.status, StatusCode::OK);
    assert!(!allowed.body.contains("Kirim ulang link"));
    let again = visitor.get(&format!("/verify-email/{token}")).await?;
    assert_eq!(again.location(), Some("/"));
    assert!(visitor.get("/").await?.body.contains("tidak valid"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn unverified_agencies_cannot_add_workers_and_can_resend(pool: PgPool) -> TestResult {
    let server = brevo().await;
    let mut agency = app_with_email(&pool, &server).await?;
    let mut fields = visitor_registration("mitra@contoh.id", "081277770000");
    for field in &mut fields {
        if field.0 == "role" {
            field.1 = "agency";
        }
    }
    agency.post_form("/register", &fields).await?;
    sent_emails(&server, 1).await?;
    let blocked = agency.get("/agency/workers/create").await?;
    assert_eq!(blocked.location(), Some("/agency/workers"));
    let resent = agency
        .post_form_with_headers(
            "/verify-email/resend",
            &[],
            &[("referer", "http://localhost/agency/workers")],
        )
        .await?;
    assert_eq!(resent.location(), Some("/agency/workers"));
    let emails = sent_emails(&server, 2).await?;
    let token = token_from(&emails[1], "verify-email")?;
    let old_token = token_from(&emails[0], "verify-email")?;
    agency.get(&format!("/verify-email/{old_token}")).await?;
    let still_blocked = agency.get("/agency/workers/create").await?;
    assert_eq!(still_blocked.status, StatusCode::SEE_OTHER);
    agency.get(&format!("/verify-email/{token}")).await?;
    assert_eq!(
        agency.get("/agency/workers/create").await?.status,
        StatusCode::OK
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn changing_password_keeps_current_session_and_ends_others(pool: PgPool) -> TestResult {
    let mut current = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    register_visitor(&mut current).await?;
    let mut other = TestApp::new_from(&current);
    other.login(VISITOR_EMAIL, "rahasia123").await?;
    assert_eq!(other.get("/pesanan").await?.status, StatusCode::OK);
    let changed = current
        .post_form(
            "/profil/password",
            &[
                ("current_password", "rahasia123"),
                ("new_password", NEW_PASSWORD),
                ("new_password_confirmation", NEW_PASSWORD),
            ],
        )
        .await?;
    assert_eq!(changed.status, StatusCode::SEE_OTHER);
    assert_eq!(current.get("/pesanan").await?.status, StatusCode::OK);
    assert_ne!(other.get("/pesanan").await?.status, StatusCode::OK);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn emails_use_action_labels_and_matching_footer(pool: PgPool) -> TestResult {
    let server = brevo().await;
    let mut visitor = app_with_email(&pool, &server).await?;
    register_visitor(&mut visitor).await?;
    let mut guest = TestApp::new_from(&visitor);
    guest
        .post_form("/forgot-password", &[("email", VISITOR_EMAIL)])
        .await?;
    let emails = sent_emails(&server, 2).await?;
    let verify_html = emails[0]["htmlContent"].as_str().unwrap_or_default();
    assert!(verify_html.contains(">Verifikasi email</a>"));
    assert!(verify_html.contains("karena mendaftar di"));
    let reset_html = emails[1]["htmlContent"].as_str().unwrap_or_default();
    assert!(reset_html.contains(">Atur ulang kata sandi</a>"));
    assert!(reset_html.contains("Abaikan email ini jika Anda tidak memintanya"));
    assert!(!reset_html.contains("Buka di"));
    assert!(reset_html.contains("Tombol tidak berfungsi? Salin link ini ke browser:"));
    assert!(reset_html.contains(">http://localhost/reset-password/"));
    let reset_text = emails[1]["textContent"].as_str().unwrap_or_default();
    assert!(reset_text.contains("Atur ulang kata sandi: http://localhost/reset-password/"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_previews_email_templates(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin
        .login(testkit::ADMIN_EMAIL, testkit::ADMIN_PASSWORD)
        .await?;
    let expected = [
        ("verification", "Verifikasi email</a>"),
        (
            "password-reset",
            ">http://localhost/reset-password/contoh-token</a>",
        ),
        ("notification", "Pembayaran diterima"),
        ("test", "Buka pengaturan email</a>"),
    ];
    for (kind, marker) in expected {
        let page = admin
            .get(&format!("/admin/settings/email/preview/{kind}"))
            .await?;
        assert_eq!(page.status, StatusCode::OK, "{kind}");
        assert!(page.body.contains(marker), "{kind} harus memuat {marker}");
    }
    let settings = admin.get("/admin/settings?tab=email").await?;
    assert!(
        settings
            .body
            .contains("/admin/settings/email/preview/password-reset")
    );
    assert_eq!(
        admin
            .get("/admin/settings/email/preview/lain")
            .await?
            .status,
        StatusCode::NOT_FOUND
    );
    let mut agency = TestApp::new_from(&admin);
    agency
        .login(testkit::DEMO_AGENCY_EMAIL, testkit::DEMO_PASSWORD)
        .await?;
    assert_eq!(
        agency
            .get("/admin/settings/email/preview/test")
            .await?
            .status,
        StatusCode::FORBIDDEN
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_can_mark_email_verified(pool: PgPool) -> TestResult {
    let server = brevo().await;
    let mut visitor = app_with_email(&pool, &server).await?;
    register_visitor(&mut visitor).await?;
    let mut admin = TestApp::new_from(&visitor);
    admin
        .login(testkit::ADMIN_EMAIL, testkit::ADMIN_PASSWORD)
        .await?;
    let pending = admin.get("/admin/users?verified=no").await?;
    assert!(pending.body.contains(VISITOR_EMAIL));
    assert!(!pending.body.contains(testkit::DEMO_AGENCY_EMAIL));
    let user_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(VISITOR_EMAIL)
        .fetch_one(&pool)
        .await?;
    let form = admin.get(&format!("/admin/users/{user_id}/edit")).await?;
    assert!(form.body.contains("Tandai terverifikasi"));
    let marked = admin
        .post_form(&format!("/admin/users/{user_id}/verify-email"), &[])
        .await?;
    assert_eq!(
        marked.location(),
        Some(format!("/admin/users/{user_id}/edit").as_str())
    );
    assert!(
        !admin
            .get(&format!("/admin/users/{user_id}/edit"))
            .await?
            .body
            .contains("Tandai terverifikasi")
    );
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'user.email_verified_by_admin' AND entity_id = $1",
    )
    .bind(user_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(audited, 1);
    let public_id: String =
        sqlx::query_scalar("SELECT public_id FROM workers WHERE name = 'Siti Aminah'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        visitor.get(&format!("/checkout/{public_id}")).await?.status,
        StatusCode::OK
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_email_catalog_lists_every_recipient(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin
        .login(testkit::ADMIN_EMAIL, testkit::ADMIN_PASSWORD)
        .await?;
    let catalog = admin.get("/admin/settings/email/catalog").await?;
    assert_eq!(catalog.status, StatusCode::OK);
    for subject in [
        "Kontrak baru menunggu persetujuan",
        "Nominal pembayaran tidak cocok",
        "Kontrak disetujui",
        "Verifikasi alamat email Anda",
    ] {
        assert!(
            catalog.body.contains(subject),
            "katalog harus memuat {subject}"
        );
    }
    let agency = admin
        .get("/admin/settings/email/preview/notification/payout_failed/agency")
        .await?;
    assert_eq!(agency.status, StatusCode::OK);
    assert!(agency.body.contains("Halo Amanah Jaya Mandiri"));
    assert!(agency.body.contains("/agency/orders/"));
    let to_admin = admin
        .get("/admin/settings/email/preview/notification/dispute_opened/admin")
        .await?;
    assert!(to_admin.body.contains("/admin/disputes/"));
    let mismatch = admin
        .get("/admin/settings/email/preview/notification/payout_failed/visitor")
        .await?;
    assert_eq!(mismatch.status, StatusCode::NOT_FOUND);
    let unknown_role = admin
        .get("/admin/settings/email/preview/notification/payout_failed/tamu")
        .await?;
    assert_eq!(unknown_role.status, StatusCode::NOT_FOUND);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn pending_verification_alerts_are_deduplicated(pool: PgPool) -> TestResult {
    let _app = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    for _ in 0..3 {
        let mut tx = pool.begin().await?;
        db::notifications::notify_admins_pending(&mut tx, "bank_account", 9_999, "BCA ••••1234")
            .await?;
        tx.commit().await?;
    }
    let alerts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications WHERE kind = 'verification_pending' AND data->>'key' = 'bank_account:9999'",
    )
    .fetch_one(&pool)
    .await?;
    let admins: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM user_roles ur JOIN roles r ON r.id = ur.role_id WHERE r.code = 'admin'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(alerts, admins);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn housekeeping_purges_stale_tokens_and_email_jobs(pool: PgPool) -> TestResult {
    let _app = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    let user_id: i64 = sqlx::query_scalar("SELECT id FROM users ORDER BY id LIMIT 1")
        .fetch_one(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO account_tokens (user_id, purpose, token_hash, expires_at, used_at) VALUES
         ($1, 'password_reset', 'lama', now() - interval '10 days', NULL),
         ($1, 'password_reset', 'bekas', now() + interval '1 hour', now() - interval '8 days'),
         ($1, 'email_verification', 'aktif', now() + interval '1 day', NULL)",
    )
    .bind(user_id)
    .execute(&pool)
    .await?;
    sqlx::query("DELETE FROM jobs").execute(&pool).await?;
    sqlx::query(
        "INSERT INTO jobs (queue, kind, payload, done_at) VALUES
         ('email', 'notification_email', '{}'::jsonb, now() - interval '40 days'),
         ('email', 'notification_email', '{}'::jsonb, now() - interval '2 days'),
         ('email', 'notification_email', '{}'::jsonb, NULL)",
    )
    .execute(&pool)
    .await?;
    let purged = db::housekeeping::purge(&pool).await?;
    assert_eq!((purged.tokens, purged.email_jobs), (2, 1));
    let remaining: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM account_tokens")
        .fetch_all(&pool)
        .await?;
    assert_eq!(remaining, vec!["aktif".to_owned()]);
    let stats = db::email_queue::stats(&pool).await?;
    assert_eq!((stats.pending, stats.sent), (1, 1));
    Ok(())
}
