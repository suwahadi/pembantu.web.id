mod support;

use axum::http::StatusCode;
use sqlx::PgPool;
use support::{TestApp, TestResult, visitor_registration};

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn health_reports_database_ok(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    let response = app.get("/api/health").await?;
    assert_eq!(response.status, StatusCode::OK);
    assert!(response.body.contains("\"database\":\"ok\""));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn visitor_registers_onboards_and_reaches_orders(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    let form = visitor_registration("budi@contoh.id", "081234567890");
    let response = app.post_form("/register", &form).await?;
    assert_eq!(response.status, StatusCode::SEE_OTHER);
    assert_eq!(response.location(), Some("/onboarding"));

    let onboarding = app.get("/onboarding").await?;
    assert!(onboarding.body.contains("Akun berhasil dibuat"));

    let finished = app.post_form("/onboarding", &[]).await?;
    assert_eq!(finished.location(), Some("/pesanan"));

    let orders = app.get("/pesanan").await?;
    assert_eq!(orders.status, StatusCode::OK);
    assert!(orders.body.contains("Belum ada pesanan"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn registration_reports_validation_and_duplicates(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    let invalid = app.post_form("/register", &[("role", "admin")]).await?;
    assert_eq!(invalid.status, StatusCode::OK);
    assert!(invalid.body.contains("Pilih jenis akun Anda"));
    assert!(invalid.body.contains("Nama lengkap wajib diisi"));

    app.post_form(
        "/register",
        &visitor_registration("budi@contoh.id", "081234567890"),
    )
    .await?;
    let mut other = TestApp::new_from(&app);
    let duplicate = other
        .post_form(
            "/register",
            &visitor_registration("BUDI@contoh.id", "081234567899"),
        )
        .await?;
    assert!(duplicate.body.contains("Email ini sudah terdaftar"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn agency_registration_creates_unverified_agency(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool.clone()).await?;
    let mut form = visitor_registration("agency@contoh.id", "081234567891");
    form.retain(|(key, _)| *key != "role");
    form.push(("role", "agency"));
    app.post_form("/register", &form).await?;
    app.post_form("/onboarding", &[]).await?;

    let dashboard = app.get("/agency").await?;
    assert_eq!(dashboard.status, StatusCode::OK);
    assert!(dashboard.body.contains("Menunggu verifikasi"));

    let status: String = sqlx::query_scalar("SELECT verification_status FROM agencies")
        .fetch_one(&pool)
        .await?;
    assert_eq!(status, "unverified");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn guests_are_redirected_and_visitors_are_forbidden_from_admin(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    let guest = app.get("/admin").await?;
    assert_eq!(guest.status, StatusCode::SEE_OTHER);
    assert_eq!(guest.location(), Some("/login"));

    app.post_form(
        "/register",
        &visitor_registration("budi@contoh.id", "081234567890"),
    )
    .await?;
    let forbidden = app.get("/admin").await?;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn login_returns_to_intended_page(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    app.post_form(
        "/register",
        &visitor_registration("budi@contoh.id", "081234567890"),
    )
    .await?;
    app.post_form("/onboarding", &[]).await?;
    app.post_form("/logout", &[]).await?;

    app.get("/profil").await?;
    let login = app
        .post_form(
            "/login",
            &[("email", "budi@contoh.id"), ("password", "rahasia123")],
        )
        .await?;
    assert_eq!(login.location(), Some("/profil"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn login_throttles_after_repeated_failures(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    let attempt = [("email", "tidak@ada.id"), ("password", "salah")];
    for _ in 0..5 {
        let response = app.post_form("/login", &attempt).await?;
        assert!(response.body.contains("Email atau kata sandi salah"));
    }
    let blocked = app.post_form("/login", &attempt).await?;
    assert!(blocked.body.contains("Terlalu banyak percobaan masuk"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn legacy_bcrypt_password_is_upgraded_on_login(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool.clone()).await?;
    let legacy = bcrypt::hash("password-lama", 4)?.replacen("$2b$", "$2y$", 1);
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (name, email, phone, password_hash, onboarded_at)
         VALUES ('Pengguna Lama', 'lama@contoh.id', '081299999999', $1, now()) RETURNING id",
    )
    .bind(&legacy)
    .fetch_one(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id) SELECT $1, id FROM roles WHERE code = 'visitor'",
    )
    .bind(user_id)
    .execute(&pool)
    .await?;

    let login = app
        .post_form(
            "/login",
            &[("email", "lama@contoh.id"), ("password", "password-lama")],
        )
        .await?;
    assert_eq!(login.location(), Some("/pesanan"));

    let stored: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&pool)
        .await?;
    assert!(stored.starts_with("$argon2id$"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn cross_origin_form_posts_are_rejected(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    let response = app
        .post_form_with_headers(
            "/login",
            &[("email", "a@b.id"), ("password", "x")],
            &[
                ("origin", "https://evil.example"),
                ("sec-fetch-site", "cross-site"),
            ],
        )
        .await?;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn profile_update_rejects_phone_owned_by_another_user(pool: PgPool) -> TestResult {
    let mut first = TestApp::new(pool.clone()).await?;
    first
        .post_form(
            "/register",
            &visitor_registration("satu@contoh.id", "081211111111"),
        )
        .await?;
    let mut second = TestApp::new_from(&first);
    second
        .post_form(
            "/register",
            &visitor_registration("dua@contoh.id", "081222222222"),
        )
        .await?;

    let response = second
        .post_form(
            "/profil",
            &[
                ("name", "Dua"),
                ("email", "dua@contoh.id"),
                ("phone", "081211111111"),
                ("address", ""),
            ],
        )
        .await?;
    assert!(response.body.contains("Nomor telepon sudah terdaftar"));
    Ok(())
}
