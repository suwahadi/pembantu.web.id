use axum::http::StatusCode;
use sqlx::PgPool;
use testkit::{
    ADMIN_EMAIL, ADMIN_PASSWORD, DEMO_AGENCY_EMAIL, DEMO_PASSWORD, TestApp, TestResult,
    seed_admin_and_demo, visitor_registration,
};

const ADMIN_PAGES: [&str; 12] = [
    "/admin",
    "/admin/users",
    "/admin/users/create",
    "/admin/orders",
    "/admin/payments",
    "/admin/escrow",
    "/admin/wallet-ledger",
    "/admin/audit-logs",
    "/admin/disputes",
    "/admin/refunds",
    "/admin/payouts",
    "/admin/agencies",
];

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_pages_require_admin_role(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    let mut agency = TestApp::new_from(&admin);
    agency.login(DEMO_AGENCY_EMAIL, DEMO_PASSWORD).await?;
    let mut visitor = TestApp::new_from(&admin);
    visitor
        .post_form(
            "/register",
            &visitor_registration("budi@contoh.id", "081234567890"),
        )
        .await?;
    for page in ADMIN_PAGES {
        assert_eq!(
            admin.get(page).await?.status,
            StatusCode::OK,
            "admin harus bisa membuka {page}"
        );
        assert_eq!(
            agency.get(page).await?.status,
            StatusCode::FORBIDDEN,
            "agency tidak boleh membuka {page}"
        );
        assert_eq!(
            visitor.get(page).await?.status,
            StatusCode::FORBIDDEN,
            "visitor tidak boleh membuka {page}"
        );
    }
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_creates_and_deactivates_users(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    let created = admin
        .post_form(
            "/admin/users/create",
            &[
                ("name", "Mitra Baru"),
                ("email", "mitra@contoh.id"),
                ("phone", "081277770000"),
                ("password", "rahasia123"),
                ("role_agency", "1"),
                ("status", "active"),
            ],
        )
        .await?;
    assert_eq!(created.location(), Some("/admin/users"));
    let user_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'mitra@contoh.id'")
        .fetch_one(&pool)
        .await?;
    let agency_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM agencies WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(agency_rows, 1);

    let mut mitra = TestApp::new_from(&admin);
    mitra.login("mitra@contoh.id", "rahasia123").await?;
    assert_eq!(mitra.get("/agency").await?.status, StatusCode::OK);

    admin
        .post_form(
            &format!("/admin/users/{user_id}/edit"),
            &[
                ("name", "Mitra Baru"),
                ("email", "mitra@contoh.id"),
                ("phone", "081277770000"),
                ("role_agency", "1"),
                ("status", "inactive"),
            ],
        )
        .await?;
    let kicked = mitra.get("/agency").await?;
    assert_eq!(
        kicked.location(),
        Some("/login"),
        "sesi pengguna nonaktif harus berakhir"
    );
    let mut retry = TestApp::new_from(&admin);
    let denied = retry.login("mitra@contoh.id", "rahasia123").await?;
    assert!(denied.body.contains("Akun Anda dinonaktifkan"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_cannot_lock_out_own_account(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(ADMIN_EMAIL)
        .fetch_one(&pool)
        .await?;
    let response = admin
        .post_form(
            &format!("/admin/users/{admin_id}/edit"),
            &[
                ("name", "Admin"),
                ("email", ADMIN_EMAIL),
                ("phone", "081200000009"),
                ("role_visitor", "1"),
                ("status", "inactive"),
            ],
        )
        .await?;
    assert!(
        response
            .body
            .contains("Anda tidak dapat mencabut peran admin dari akun sendiri")
    );
    assert!(
        response
            .body
            .contains("Anda tidak dapat menonaktifkan akun sendiri")
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn reconciliation_flags_tampered_ledger_once(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    assert!(db::reports::reconcile(&pool).await?.is_empty());

    sqlx::query(
        "INSERT INTO wallet_ledgers (entry_key, debit_account, credit_account, amount_idr, ref_type, ref_id)
         VALUES ('MANUAL:1', 'external:gateway', 'escrow:hold', 1000, 'order', 0)",
    )
    .execute(&pool)
    .await?;
    let mismatches = db::reports::reconcile(&pool).await?;
    assert_eq!(mismatches.len(), 1);
    let dashboard = admin.get("/admin").await?;
    assert!(dashboard.body.contains("Peringatan rekonsiliasi ledger"));

    let state = admin.state()?;
    web::jobs::run_once(&state).await?;
    web::jobs::run_once(&state).await?;
    let alerts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM notifications WHERE kind = 'ledger_mismatch'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(alerts, 1, "admin hanya diberi tahu sekali per hari");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn wallet_ledger_shows_running_balance(pool: PgPool) -> TestResult {
    let mut visitor = TestApp::new(pool.clone()).await?;
    visitor
        .post_form(
            "/register",
            &visitor_registration("budi@contoh.id", "081234567890"),
        )
        .await?;
    let visitor_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'budi@contoh.id'")
        .fetch_one(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO wallet_ledgers (entry_key, debit_account, credit_account, amount_idr, ref_type, ref_id, description)
         VALUES ('T:1', 'escrow:hold', $1, 750000, 'order', 1, 'Dana dikembalikan'),
                ('T:2', $1, 'external:bank_out', 250000, 'refund', 1, 'Refund ditransfer')",
    )
    .bind(format!("customer:{visitor_id}:refundable"))
    .execute(&pool)
    .await?;
    let page = visitor.get("/wallet-ledger").await?;
    assert!(page.body.contains("Rp 500.000"));
    assert!(page.body.contains("Refund ditransfer"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_lists_are_paginated_with_filters(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    sqlx::query(
        "INSERT INTO audit_logs (action, entity_type, entity_id, actor_role, after_data)
         SELECT 'uji.paginasi', 'test', g, 'system', '{}'::jsonb FROM generate_series(1, 120) g",
    )
    .execute(&pool)
    .await?;
    let first = admin.get("/admin/audit-logs?action=uji.paginasi").await?;
    assert!(
        first
            .body
            .contains("Halaman <b class=\"text-ink\">1</b> dari 3")
    );
    assert!(
        first
            .body
            .contains("href=\"/admin/audit-logs?action=uji.paginasi&#38;page=2\" rel=\"next\"")
    );
    let last = admin
        .get("/admin/audit-logs?action=uji.paginasi&page=3")
        .await?;
    assert_eq!(last.status, StatusCode::OK);
    assert!(!last.body.contains("rel=\"next\""));
    assert!(last.body.contains("rel=\"prev\""));
    let invalid = admin.get("/admin/audit-logs?page=abc").await?;
    assert_eq!(invalid.status, StatusCode::OK);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_exports_csv_with_active_filters(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    let exports = [
        (
            "/admin/orders/export.csv?status=paid_escrow",
            "Kode order,Status,Pengunjung",
        ),
        (
            "/admin/payments/export.csv",
            "Kode order,Pengunjung,Status,Nominal (Rp)",
        ),
        (
            "/admin/wallet-ledger/export.csv?account=escrow%3Ahold",
            "Waktu,Entry key,Debit,Kredit",
        ),
        (
            "/admin/audit-logs/export.csv?action=uji",
            "Waktu,Aksi,Entitas",
        ),
        ("/admin/refunds/export.csv", "Kode order,Pengunjung,Status"),
        ("/admin/payouts/export.csv", "Kode order,Agency,Status"),
    ];
    for (path, header) in exports {
        let response = admin.get(path).await?;
        assert_eq!(response.status, StatusCode::OK, "{path}");
        let content_type = response
            .headers
            .get("content-type")
            .and_then(|value| value.to_str().ok());
        assert_eq!(content_type, Some("text/csv; charset=utf-8"), "{path}");
        let disposition = response
            .headers
            .get("content-disposition")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        assert!(disposition.starts_with("attachment; filename="), "{path}");
        assert!(response.body.starts_with('\u{feff}'), "{path}");
        assert!(
            response.body.contains(header),
            "{path} harus memuat {header}"
        );
    }
    let exported: Vec<String> = sqlx::query_scalar(
        "SELECT after_data->>'dataset' FROM audit_logs WHERE action = 'data_exported' ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        exported,
        [
            "orders",
            "payments",
            "wallet-ledger",
            "audit-log",
            "refunds",
            "payouts"
        ]
    );
    let filters: String = sqlx::query_scalar(
        "SELECT after_data->'filters'->>'status' FROM audit_logs WHERE action = 'data_exported' ORDER BY id LIMIT 1",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(filters, "paid_escrow");
    let page = admin.get("/admin/orders?status=paid_escrow").await?;
    assert!(
        page.body
            .contains("href=\"/admin/orders/export.csv?status=paid_escrow\"")
    );
    let mut agency = TestApp::new_from(&admin);
    agency.login(DEMO_AGENCY_EMAIL, DEMO_PASSWORD).await?;
    assert_eq!(
        agency.get("/admin/orders/export.csv").await?.status,
        StatusCode::FORBIDDEN
    );
    Ok(())
}

async fn audit_actions(pool: &PgPool, email: &str) -> TestResult<Vec<String>> {
    for _ in 0..50 {
        let actions: Vec<String> = sqlx::query_scalar(
            "SELECT a.action FROM audit_logs a JOIN users u ON u.id = a.entity_id
             WHERE a.entity_type = 'user' AND a.action LIKE 'user.login%' AND u.email = $1 ORDER BY a.id",
        )
        .bind(email)
        .fetch_all(pool)
        .await?;
        if actions.len() >= 2 {
            return Ok(actions);
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Err("audit login tidak tercatat".into())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn logins_are_recorded_in_audit_log(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    app.login(ADMIN_EMAIL, "salah-sandi").await?;
    app.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    app.login("tidak-terdaftar@contoh.id", "apa-saja").await?;
    assert_eq!(
        audit_actions(&pool, ADMIN_EMAIL).await?,
        ["user.login_failed", "user.login"]
    );
    let reason: String = sqlx::query_scalar(
        "SELECT after_data->>'reason' FROM audit_logs WHERE action = 'user.login_failed' LIMIT 1",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(reason, "kata sandi salah");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn verification_lists_default_to_all_with_status_aware_actions(pool: PgPool) -> TestResult {
    let mut admin = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    let agencies = admin.get("/admin/agencies").await?;
    assert!(agencies.body.contains("Amanah Jaya Mandiri"));
    assert!(agencies.body.contains("Cabut verifikasi"));
    assert!(!agencies.body.contains(">Verifikasi</button>"));
    assert!(
        agencies.body.contains("<option value=\"\" selected")
            || agencies
                .body
                .contains("<option value=\"\">Semua status</option>")
    );
    let pending = admin.get("/admin/agencies?status=unverified").await?;
    assert!(!pending.body.contains("Amanah Jaya Mandiri"));
    assert!(pending.body.contains("Reset filter"));
    let workers = admin.get("/admin/workers").await?;
    assert!(workers.body.contains("Siti Aminah"));
    let legacy_all = admin.get("/admin/workers?status=all").await?;
    assert!(legacy_all.body.contains("Siti Aminah"));
    let payments = admin.get("/admin/payments").await?;
    assert!(payments.body.contains("data-auto-submit"));
    assert!(!payments.body.contains("rounded-full px-4 py-1.5"));
    Ok(())
}
