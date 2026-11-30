use axum::http::StatusCode;
use sqlx::PgPool;
use testkit::{
    ADMIN_EMAIL, ADMIN_PASSWORD, DEMO_AGENCY_EMAIL, DEMO_PASSWORD, TestApp, TestResult,
    seed_admin_and_demo, visitor_registration,
};

fn png_pixel() -> TestResult<Vec<u8>> {
    let image = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 255, 255, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

async fn scalar_i64(pool: &PgPool, sql: &'static str) -> TestResult<i64> {
    Ok(sqlx::query_scalar(sql).fetch_one(pool).await?)
}

async fn worker_form(pool: &PgPool, name: &'static str) -> TestResult<Vec<(&'static str, String)>> {
    let category = scalar_i64(pool, "SELECT id FROM service_categories WHERE code = 'ART'").await?;
    let location = scalar_i64(pool, "SELECT id FROM locations WHERE slug = 'depok'").await?;
    Ok(vec![
        ("name", name.to_owned()),
        ("category_id", category.to_string()),
        ("is_available", "1".to_owned()),
        ("is_active", "1".to_owned()),
        ("pricing_type", "monthly".to_owned()),
        ("pricing_price", "3.000.000".to_owned()),
        ("default_pricing", "0".to_owned()),
        ("area_location", location.to_string()),
        ("primary_area", "0".to_owned()),
    ])
}

fn borrowed<'a>(fields: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    fields
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect()
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn catalog_lists_verified_workers_with_filters(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    let all = app.get("/cari").await?;
    assert!(all.body.contains("8 tenaga kerja ditemukan"));

    let babysitters = app.get("/cari?kategori=babysitter").await?;
    assert!(babysitters.body.contains("2 tenaga kerja ditemukan"));

    let partial = app.get("/cari?lokasi=bekasi").await?;
    assert!(partial.body.contains("2 tenaga kerja ditemukan"));

    let none = app.get("/cari?q=tidak-ada-nama-ini").await?;
    assert!(none.body.contains("Belum ada tenaga kerja yang cocok"));

    let legacy = app.get("/search?kategori=sopir").await?;
    assert_eq!(legacy.status, StatusCode::MOVED_PERMANENTLY);
    assert_eq!(legacy.location(), Some("/cari?kategori=sopir"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn new_worker_is_hidden_until_admin_verifies(pool: PgPool) -> TestResult {
    let mut agency = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    agency.login(DEMO_AGENCY_EMAIL, DEMO_PASSWORD).await?;

    let fields = worker_form(&pool, "Ani Rahmawati").await?;
    let photo = png_pixel()?;
    let created = agency
        .post_multipart(
            "/agency/workers/create",
            &borrowed(&fields),
            Some(("photo", &photo)),
        )
        .await?;
    assert_eq!(created.location(), Some("/agency/workers"));

    let public_id: String =
        sqlx::query_scalar("SELECT public_id FROM workers WHERE name = 'Ani Rahmawati'")
            .fetch_one(&pool)
            .await?;
    let mut visitor = TestApp::new_from(&agency);
    assert_eq!(
        visitor.get(&format!("/worker/{public_id}")).await?.status,
        StatusCode::NOT_FOUND
    );

    let mut admin = TestApp::new_from(&agency);
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    admin
        .post_form(
            &format!("/admin/workers/{public_id}/review"),
            &[("decision", "reject"), ("reason", "")],
        )
        .await?;
    let detail = admin.get(&format!("/admin/workers/{public_id}")).await?;
    assert!(detail.body.contains("alasan penolakan wajib diisi"));

    admin
        .post_form(
            &format!("/admin/workers/{public_id}/review"),
            &[("decision", "approve")],
        )
        .await?;
    let profile = visitor.get(&format!("/worker/{public_id}")).await?;
    assert_eq!(profile.status, StatusCode::OK);
    assert!(profile.body.contains("Ani Rahmawati"));
    assert!(profile.body.contains("Rp 3.000.000"));
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications n JOIN workers w ON n.data->>'key' = 'worker:' || w.id
         WHERE n.kind = 'verification_pending' AND w.public_id = $1",
    )
    .bind(&public_id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(pending, 1);
    let verified: String = sqlx::query_scalar(
        "SELECT n.data->>'name' FROM notifications n JOIN users u ON u.id = n.user_id
         WHERE n.kind = 'worker_verified' AND u.email = $1",
    )
    .bind(DEMO_AGENCY_EMAIL)
    .fetch_one(&pool)
    .await?;
    assert_eq!(verified, "Ani Rahmawati");
    let agency_inbox = agency.get("/notifikasi").await?;
    assert!(
        agency_inbox
            .body
            .contains("Ani Rahmawati sudah diverifikasi admin")
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn renaming_verified_worker_requires_reverification(pool: PgPool) -> TestResult {
    let mut agency = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    agency.login(DEMO_AGENCY_EMAIL, DEMO_PASSWORD).await?;
    let public_id: String =
        sqlx::query_scalar("SELECT public_id FROM workers WHERE name = 'Siti Aminah'")
            .fetch_one(&pool)
            .await?;

    let fields = worker_form(&pool, "Siti Aminah Putri").await?;
    agency
        .post_multipart(
            &format!("/agency/workers/{public_id}/edit"),
            &borrowed(&fields),
            None,
        )
        .await?;
    let status: String =
        sqlx::query_scalar("SELECT verification_status FROM workers WHERE public_id = $1")
            .bind(&public_id)
            .fetch_one(&pool)
            .await?;
    assert_eq!(status, "unverified");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn worker_upload_rejects_non_image_files(pool: PgPool) -> TestResult {
    let mut agency = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    agency.login(DEMO_AGENCY_EMAIL, DEMO_PASSWORD).await?;
    let fields = worker_form(&pool, "Budi Kebun").await?;
    let response = agency
        .post_multipart(
            "/agency/workers/create",
            &borrowed(&fields),
            Some(("photo", b"<?php echo 1; ?>")),
        )
        .await?;
    assert!(
        response
            .body
            .contains("Foto harus berformat JPG, PNG, atau WebP")
    );
    let count = scalar_i64(
        &pool,
        "SELECT count(*) FROM workers WHERE name = 'Budi Kebun'",
    )
    .await?;
    assert_eq!(count, 0);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn agency_cannot_edit_other_agency_worker(pool: PgPool) -> TestResult {
    let mut other = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    let mut form = visitor_registration("lain@contoh.id", "081266666666");
    form.retain(|(key, _)| *key != "role");
    form.push(("role", "agency"));
    other.post_form("/register", &form).await?;
    let public_id: String = sqlx::query_scalar("SELECT public_id FROM workers LIMIT 1")
        .fetch_one(&pool)
        .await?;
    let response = other
        .get(&format!("/agency/workers/{public_id}/edit"))
        .await?;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn bank_account_must_be_verified_before_primary(pool: PgPool) -> TestResult {
    let mut visitor = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    visitor
        .post_form(
            "/register",
            &visitor_registration("budi@contoh.id", "081234567890"),
        )
        .await?;
    visitor
        .post_form(
            "/rekening-bank",
            &[
                ("bank_code", "bca"),
                ("account_no", "1234567890"),
                ("account_name", "Budi Santoso"),
            ],
        )
        .await?;
    let account_id = scalar_i64(
        &pool,
        "SELECT id FROM bank_accounts WHERE account_name = 'Budi Santoso'",
    )
    .await?;

    visitor
        .post_form(&format!("/rekening-bank/{account_id}/primary"), &[])
        .await?;
    let page = visitor.get("/rekening-bank").await?;
    assert!(
        page.body
            .contains("Hanya rekening yang sudah terverifikasi")
    );

    let mut stranger = TestApp::new_from(&visitor);
    stranger
        .post_form(
            "/register",
            &visitor_registration("lain@contoh.id", "081255555555"),
        )
        .await?;
    let denied = stranger
        .post_form(&format!("/rekening-bank/{account_id}/delete"), &[])
        .await?;
    assert_eq!(denied.status, StatusCode::NOT_FOUND);

    let mut admin = TestApp::new_from(&visitor);
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    admin
        .post_form(
            &format!("/admin/bank-accounts/{account_id}/review"),
            &[("decision", "approve")],
        )
        .await?;
    visitor
        .post_form(&format!("/rekening-bank/{account_id}/primary"), &[])
        .await?;
    let primary = scalar_i64(
        &pool,
        "SELECT COALESCE(primary_bank_account_id, 0) FROM users WHERE email = 'budi@contoh.id'",
    )
    .await?;
    assert_eq!(primary, account_id);
    Ok(())
}
