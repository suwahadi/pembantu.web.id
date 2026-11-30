use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use testkit::{ADMIN_EMAIL, ADMIN_PASSWORD, TestApp, TestResult, seed_admin_and_demo};
use web::config::EmailEnv;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SYSTEM_PATHS: [&str; 6] = [
    "/about-us",
    "/terms-and-conditions",
    "/privacy-policy",
    "/cancellation-refund-policy",
    "/contact",
    "/faq",
];
const BREVO_KEY: &str = "xkeysib-uji-1234";

async fn admin_app(pool: &PgPool) -> TestResult<TestApp> {
    let mut app = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(pool).await?;
    app.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    Ok(app)
}

async fn page_id(pool: &PgPool, slug: &str) -> TestResult<i64> {
    Ok(sqlx::query_scalar("SELECT id FROM pages WHERE slug = $1")
        .bind(slug)
        .fetch_one(pool)
        .await?)
}

async fn setting(pool: &PgPool, key: &str) -> TestResult<Option<(String, bool)>> {
    Ok(
        sqlx::query_as("SELECT value, is_secret FROM settings WHERE key = $1")
            .bind(key)
            .fetch_optional(pool)
            .await?,
    )
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn system_pages_are_public_and_cannot_be_deleted(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    for path in SYSTEM_PATHS {
        assert_eq!(
            guest.get(path).await?.status,
            StatusCode::OK,
            "{path} harus tampil"
        );
    }
    let home = guest.get("/").await?;
    assert!(home.body.contains("href=\"/privacy-policy\""));
    let id = page_id(&pool, "about-us").await?;
    let deleted = admin
        .post_form(&format!("/admin/pages/{id}/delete"), &[])
        .await?;
    assert_eq!(deleted.location(), Some("/admin/pages"));
    assert_eq!(page_id(&pool, "about-us").await?, id);
    let renamed = admin
        .post_form(
            &format!("/admin/pages/{id}"),
            &[
                ("title", "Tentang Pembantu"),
                ("slug", "tentang"),
                ("body_markdown", "Kami **marketplace** jasa rumah tangga."),
                ("is_published", "1"),
                ("show_in_footer", "1"),
                ("sort_order", "1"),
            ],
        )
        .await?;
    assert_eq!(renamed.location(), Some("/admin/pages"));
    let about = guest.get("/about-us").await?;
    assert!(about.body.contains("Tentang Pembantu"));
    assert!(about.body.contains("<strong>marketplace</strong>"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn admin_manages_custom_pages(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    let created = admin
        .post_form(
            "/admin/pages/new",
            &[
                ("title", "Panduan Agency"),
                (
                    "body_markdown",
                    "## Mulai\n\n<script>alert(1)</script>Daftar sebagai agency.",
                ),
                ("is_published", "1"),
                ("show_in_footer", "1"),
                ("sort_order", "10"),
            ],
        )
        .await?;
    assert_eq!(created.location(), Some("/admin/pages"));
    let page = guest.get("/pages/panduan-agency").await?;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("Daftar sebagai agency."));
    assert!(!page.body.contains("<script>alert(1)</script>"));
    assert!(
        guest
            .get("/")
            .await?
            .body
            .contains("href=\"/pages/panduan-agency\"")
    );
    let taken = admin
        .post_form(
            "/admin/pages/new",
            &[
                ("title", "Syarat"),
                ("slug", "terms-and-conditions"),
                ("body_markdown", "Isi halaman."),
            ],
        )
        .await?;
    assert_eq!(taken.status, StatusCode::OK);
    assert_eq!(
        guest.get("/pages/about-us").await?.status,
        StatusCode::NOT_FOUND
    );
    let id = page_id(&pool, "panduan-agency").await?;
    admin
        .post_form(&format!("/admin/pages/{id}/delete"), &[])
        .await?;
    assert_eq!(
        guest.get("/pages/panduan-agency").await?.status,
        StatusCode::NOT_FOUND
    );
    assert!(!guest.get("/").await?.body.contains("/pages/panduan-agency"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn faq_page_lists_only_published_items(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    admin
        .post_form(
            "/admin/faqs/new",
            &[
                ("question", "Apakah ada biaya pendaftaran?"),
                ("answer_markdown", "Tidak, pendaftaran **gratis**."),
                ("is_published", "1"),
                ("sort_order", "0"),
            ],
        )
        .await?;
    admin
        .post_form(
            "/admin/faqs/new",
            &[
                ("question", "Pertanyaan draf internal?"),
                ("answer_markdown", "Belum tayang."),
                ("sort_order", "1"),
            ],
        )
        .await?;
    let faq = guest.get("/faq").await?;
    assert!(faq.body.contains("Apakah ada biaya pendaftaran?"));
    assert!(faq.body.contains("<strong>gratis</strong>"));
    assert!(!faq.body.contains("Pertanyaan draf internal?"));
    let preview = admin
        .post_form("/admin/content/preview", &[("answer_markdown", "*miring*")])
        .await?;
    assert!(preview.body.contains("<em>miring</em>"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn testimonials_show_published_ratings(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    let base = [
        ("author_role", "Pengguna babysitter"),
        ("city", "Bekasi"),
        ("quote", "Pengasuhnya sabar dan prosesnya jelas sekali."),
        ("sort_order", "0"),
    ];
    let mut published = base.to_vec();
    published.extend([
        ("author_name", "Rahma Putri"),
        ("rating", "5"),
        ("is_published", "1"),
        ("is_featured", "1"),
    ]);
    let saved = admin
        .post_multipart("/admin/testimonials/new", &published, None)
        .await?;
    assert_eq!(saved.location(), Some("/admin/testimonials"));
    let mut hidden = base.to_vec();
    hidden.extend([("author_name", "Draf Tersembunyi"), ("rating", "3")]);
    admin
        .post_multipart("/admin/testimonials/new", &hidden, None)
        .await?;
    let mut invalid = base.to_vec();
    invalid.extend([
        ("author_name", "Rating Salah"),
        ("rating", "9"),
        ("is_published", "1"),
    ]);
    let rejected = admin
        .post_multipart("/admin/testimonials/new", &invalid, None)
        .await?;
    assert_eq!(rejected.status, StatusCode::OK);
    let page = guest.get("/testimonials").await?;
    assert!(page.body.contains("Rahma Putri"));
    assert!(!page.body.contains("Draf Tersembunyi"));
    assert!(!page.body.contains("Rating Salah"));
    assert!(page.body.contains("5,0"));
    assert!(guest.get("/").await?.body.contains("Rahma Putri"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn settings_apply_immediately_and_encrypt_secrets(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    let general = admin
        .post_multipart(
            "/admin/settings/general",
            &[
                ("site.name", "Rumah Bantu"),
                ("site.slogan", "Bantuan rumah tanpa cemas"),
            ],
            None,
        )
        .await?;
    assert_eq!(general.location(), Some("/admin/settings?tab=general"));
    let home = guest.get("/").await?;
    assert!(home.body.contains("Rumah Bantu"));
    assert!(home.body.contains("Bantuan rumah tanpa cemas"));
    admin
        .post_multipart(
            "/admin/settings/email",
            &[
                ("email.enabled", "true"),
                ("email.api_key", BREVO_KEY),
                ("email.sender_address", "halo@contoh.id"),
            ],
            None,
        )
        .await?;
    let (stored, is_secret) = setting(&pool, "email.api_key")
        .await?
        .ok_or("kunci tidak tersimpan")?;
    assert!(is_secret);
    assert!(stored.starts_with("v1:"));
    assert!(!stored.contains(BREVO_KEY));
    let state = admin.state()?;
    assert_eq!(state.email().api_key.as_deref(), Some(BREVO_KEY));
    let tab = admin.get("/admin/settings?tab=email").await?;
    assert!(tab.body.contains("Tersimpan terenkripsi"));
    assert!(!tab.body.contains(BREVO_KEY));
    let audit: String = sqlx::query_scalar("SELECT after_data::text FROM audit_logs WHERE action = 'settings.updated' ORDER BY id DESC LIMIT 1")
        .fetch_one(&pool)
        .await?;
    assert!(!audit.contains(BREVO_KEY));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn invalid_business_rules_are_rejected(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let fee_before = admin.state()?.business().platform_fee_bps;
    let rejected = admin
        .post_multipart(
            "/admin/settings/business",
            &[("business.platform_fee_bps", "9000")],
            None,
        )
        .await?;
    assert_eq!(rejected.status, StatusCode::OK);
    assert!(rejected.body.contains("Pengaturan belum disimpan"));
    assert_eq!(setting(&pool, "business.platform_fee_bps").await?, None);
    assert_eq!(admin.state()?.business().platform_fee_bps, fee_before);
    let saved = admin
        .post_multipart(
            "/admin/settings/business",
            &[("business.platform_fee_bps", "750")],
            None,
        )
        .await?;
    assert_eq!(saved.location(), Some("/admin/settings?tab=business"));
    assert_eq!(admin.state()?.business().platform_fee_bps, 750);
    Ok(())
}

async fn queue_admin_notification(pool: &PgPool) -> TestResult {
    sqlx::query("DELETE FROM jobs WHERE queue = 'email'")
        .execute(pool)
        .await?;
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(ADMIN_EMAIL)
        .fetch_one(pool)
        .await?;
    let mut tx = pool.begin().await?;
    db::notifications::notify(&mut tx, admin_id, "ledger_mismatch", json!({})).await?;
    tx.commit().await?;
    Ok(())
}

async fn email_app(pool: &PgPool, brevo: &MockServer) -> TestResult<TestApp> {
    let api_url = brevo.uri();
    let app = TestApp::with_config(pool.clone(), |config| {
        config.email = EmailEnv {
            enabled: true,
            api_key: Some(BREVO_KEY.to_owned()),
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

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn email_outbox_delivers_through_brevo(pool: PgPool) -> TestResult {
    let brevo = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/smtp/email"))
        .and(header("api-key", BREVO_KEY))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"messageId": "<uji@brevo>"})))
        .expect(1)
        .mount(&brevo)
        .await;
    let app = email_app(&pool, &brevo).await?;
    queue_admin_notification(&pool).await?;
    let state = app.state()?;
    assert_eq!(web::email::deliver_due(&state).await?, 1);
    let stats = db::email_queue::stats(&pool).await?;
    assert_eq!((stats.pending, stats.sent), (0, 1));
    assert_eq!(web::email::deliver_due(&state).await?, 0);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn email_outbox_retries_when_brevo_is_down(pool: PgPool) -> TestResult {
    let brevo = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/smtp/email"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&brevo)
        .await;
    let app = email_app(&pool, &brevo).await?;
    queue_admin_notification(&pool).await?;
    assert_eq!(web::email::deliver_due(&app.state()?).await?, 0);
    let stats = db::email_queue::stats(&pool).await?;
    assert_eq!((stats.pending, stats.sent), (1, 0));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn email_outbox_skips_when_disabled(pool: PgPool) -> TestResult {
    let app = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(&pool).await?;
    queue_admin_notification(&pool).await?;
    assert_eq!(web::email::deliver_due(&app.state()?).await?, 0);
    let stats = db::email_queue::stats(&pool).await?;
    assert_eq!((stats.pending, stats.sent, stats.failed), (0, 0, 1));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn generic_notification_url_verifies_signature(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    let forged = json!({
        "order_id": "PBT-000000-AAAAAA-1",
        "status_code": "200",
        "gross_amount": "100000.00",
        "signature_key": "palsu",
        "transaction_status": "settlement"
    });
    let response = app.post_json("/api/payment/notification", &forged).await?;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn robots_and_sitemap_follow_site_settings(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    let robots = guest.get("/robots.txt").await?;
    assert!(robots.body.contains("Disallow: /admin"));
    assert!(robots.body.contains("/sitemap.xml"));
    admin
        .post_multipart(
            "/admin/settings/general",
            &[
                ("site.name", "Pembantu"),
                ("site.url", "https://pembantu.web.id"),
            ],
            None,
        )
        .await?;
    let sitemap = guest.get("/sitemap.xml").await?;
    assert_eq!(sitemap.status, StatusCode::OK);
    assert!(
        sitemap
            .body
            .contains("<loc>https://pembantu.web.id/about-us</loc>")
    );
    assert!(
        sitemap
            .body
            .contains("<loc>https://pembantu.web.id/worker/")
    );
    assert!(!sitemap.body.contains("/admin"));
    admin
        .post_multipart("/admin/settings/seo", &[("seo.title", "Pembantu")], None)
        .await?;
    let closed = guest.get("/robots.txt").await?;
    assert_eq!(closed.body, "User-agent: *\nDisallow: /\n");
    Ok(())
}

async fn notify_admin(pool: &PgPool, kind: &str) -> TestResult {
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(ADMIN_EMAIL)
        .fetch_one(pool)
        .await?;
    let mut tx = pool.begin().await?;
    db::notifications::notify(&mut tx, admin_id, kind, json!({ "order_code": "PBT-UJI" })).await?;
    tx.commit().await?;
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn disabled_email_kinds_are_skipped_but_still_notify_in_app(pool: PgPool) -> TestResult {
    let brevo = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/smtp/email"))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({"messageId": "<uji@brevo>"})))
        .expect(1)
        .mount(&brevo)
        .await;
    let mut admin = email_app(&pool, &brevo).await?;
    admin.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    let settings = admin.get("/admin/settings?tab=email").await?;
    assert!(settings.body.contains("name=\"kind:ledger_mismatch\""));
    assert!(settings.body.contains("Wajib, selalu aktif"));
    let saved = admin
        .post_form(
            "/admin/settings/email/kinds",
            &[
                ("kind:payment_amount_mismatch", "1"),
                ("kind:tidak_dikenal", "1"),
            ],
        )
        .await?;
    assert_eq!(saved.location(), Some("/admin/settings?tab=email"));
    let disabled = db::email_preferences::disabled_kinds(&pool).await?;
    assert!(disabled.contains("ledger_mismatch"));
    assert!(!disabled.contains("payment_amount_mismatch"));
    assert!(!disabled.contains("tidak_dikenal"));

    sqlx::query("DELETE FROM jobs WHERE queue = 'email'")
        .execute(&pool)
        .await?;
    notify_admin(&pool, "ledger_mismatch").await?;
    notify_admin(&pool, "payment_amount_mismatch").await?;
    let state = admin.state()?;
    assert_eq!(web::email::deliver_due(&state).await?, 1);
    let stats = db::email_queue::stats(&pool).await?;
    assert_eq!((stats.pending, stats.sent, stats.failed), (0, 1, 1));
    let inbox = admin.get("/notifikasi").await?;
    assert!(inbox.body.contains("Ketidaksesuaian ledger"));
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_logs WHERE action = 'email_preferences.updated'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(audited, 1);
    let catalog = admin.get("/admin/settings/email/catalog").await?;
    assert!(catalog.body.contains("email nonaktif"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn hero_text_is_editable_with_markdown(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    let default_home = guest.get("/").await?;
    assert!(default_home.body.contains("cari bantuan yang <span class=\"hl\">bisa dipercaya</span>, bayar yang <span class=\"circled\">aman</span>."));
    assert!(
        default_home
            .body
            .contains("Semua agency sudah dicek admin.")
    );
    let tab = admin.get("/admin/settings?tab=home").await?;
    assert!(tab.body.contains("Pratinjau hero beranda"));
    assert!(tab.body.contains("name=\"home.hero_title\""));
    let saved = admin
        .post_multipart(
            "/admin/settings/home",
            &[
                (
                    "home.hero_title",
                    "Bantuan rumah yang **teruji** dan _tenang_ <script>alert(1)</script>",
                ),
                ("home.hero_subtitle", "Dana **aman** di escrow."),
            ],
            None,
        )
        .await?;
    assert_eq!(saved.location(), Some("/admin/settings?tab=home"));
    let home = guest.get("/").await?;
    assert!(home.body.contains("Bantuan rumah yang <span class=\"hl\">teruji</span> dan <span class=\"circled\">tenang</span>"));
    assert!(home.body.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!home.body.contains("<script>alert(1)</script>"));
    assert!(
        home.body
            .contains("Dana <span class=\"hl\">aman</span> di escrow.")
    );
    let preview = admin
        .post_form(
            "/admin/settings/home/preview",
            &[
                ("home.hero_title", "Coba **stabilo**"),
                ("home.hero_subtitle", ""),
            ],
        )
        .await?;
    assert!(
        preview
            .body
            .contains("Coba <span class=\"hl\">stabilo</span>")
    );
    assert!(preview.body.contains("Semua agency sudah dicek admin."));
    admin
        .post_multipart(
            "/admin/settings/home",
            &[("home.hero_title", ""), ("home.hero_subtitle", "")],
            None,
        )
        .await?;
    assert!(
        guest
            .get("/")
            .await?
            .body
            .contains("<span class=\"hl\">bisa dipercaya</span>")
    );
    Ok(())
}

fn png(width: u32, height: u32) -> TestResult<Vec<u8>> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb([200, 160, 40]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

fn captions(body: &str) -> Vec<String> {
    body.split("<span class=\"polaroid-caption\">")
        .skip(1)
        .filter_map(|rest| rest.split("</span>").next())
        .map(str::to_owned)
        .collect()
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn hero_cards_are_editable_from_settings(pool: PgPool) -> TestResult {
    let mut admin = admin_app(&pool).await?;
    let mut guest = TestApp::new_from(&admin);
    let featured = db::catalog::featured_workers(&pool).await?;
    let first = featured.first().ok_or("tidak ada tenaga kerja unggulan")?;
    let second = featured.get(1).ok_or("tenaga kerja unggulan kurang")?;
    assert_eq!(
        captions(&guest.get("/").await?.body),
        [
            format!("{} &#9733;{}", first.name, first.rating_text()),
            format!("{} &#9733;{}", second.name, second.rating_text()),
        ]
    );
    let rejected = admin
        .post_multipart(
            "/admin/settings/home",
            &[("home.card1_name", "Rina"), ("home.card1_rating", "5,5")],
            None,
        )
        .await?;
    assert!(rejected.body.contains("harus angka 0 sampai 5"));
    let photo = png(60, 60)?;
    let saved = admin
        .post_multipart(
            "/admin/settings/home",
            &[("home.card1_name", "Bu Rina"), ("home.card1_rating", "4,8")],
            Some(("home.card1_photo", &photo)),
        )
        .await?;
    assert_eq!(saved.location(), Some("/admin/settings?tab=home"));
    let stored: String =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'home.card1_photo'")
            .fetch_one(&pool)
            .await?;
    assert!(stored.starts_with("branding/") && stored.ends_with(".webp"));
    let home = guest.get("/").await?.body;
    assert_eq!(
        captions(&home),
        [
            "Bu Rina &#9733;4.8".to_owned(),
            format!("{} &#9733;{}", first.name, first.rating_text()),
        ]
    );
    assert!(home.contains(&format!("src=\"/media/{stored}\"")));
    let tab = admin.get("/admin/settings?tab=home").await?.body;
    assert!(tab.contains("Kartu foto hero"));
    assert!(tab.contains("Bu Rina &#9733;4.8"));
    admin
        .post_multipart(
            "/admin/settings/home",
            &[
                ("home.card1_name", "Bu Rina"),
                ("home.card1_rating", ""),
                ("home.card2_name", "Pak Joko"),
            ],
            None,
        )
        .await?;
    assert_eq!(
        captions(&guest.get("/").await?.body),
        ["Bu Rina".to_owned(), "Pak Joko".to_owned()]
    );
    Ok(())
}
