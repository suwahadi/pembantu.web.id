use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use image::{ImageFormat, Rgb, RgbImage};
use sqlx::PgPool;
use testkit::{ADMIN_EMAIL, ADMIN_PASSWORD, TestApp, TestResult, seed_admin_and_demo};
use web::storage_sweep::sweep_orphans;

const TESTIMONIAL_FIELDS: [(&str, &str); 6] = [
    ("author_name", "Rahma Putri"),
    ("author_role", "Pengguna babysitter"),
    ("city", "Bekasi"),
    ("rating", "5"),
    ("quote", "Pengasuhnya sabar dan prosesnya jelas sekali."),
    ("is_published", "1"),
];

fn jpeg(width: u32, height: u32) -> TestResult<Vec<u8>> {
    let image = RgbImage::from_pixel(width, height, Rgb([180, 90, 30]));
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

async fn admin_app(pool: &PgPool) -> TestResult<(TestApp, PathBuf)> {
    let mut app = TestApp::new(pool.clone()).await?;
    seed_admin_and_demo(pool).await?;
    app.login(ADMIN_EMAIL, ADMIN_PASSWORD).await?;
    let root = app.state()?.config.storage_dir.clone();
    Ok((app, root))
}

async fn testimonial_photo(pool: &PgPool) -> TestResult<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT photo_path FROM testimonials ORDER BY id DESC LIMIT 1")
            .fetch_one(pool)
            .await?,
    )
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn uploaded_photos_are_stored_as_webp(pool: PgPool) -> TestResult {
    let (mut admin, root) = admin_app(&pool).await?;
    let photo = jpeg(2400, 1200)?;
    let saved = admin
        .post_multipart(
            "/admin/testimonials/new",
            &TESTIMONIAL_FIELDS,
            Some(("photo", &photo)),
        )
        .await?;
    assert_eq!(saved.location(), Some("/admin/testimonials"));
    let path = testimonial_photo(&pool)
        .await?
        .ok_or("foto tidak tersimpan")?;
    assert!(path.starts_with("testimonials/") && path.ends_with(".webp"));
    let stored = std::fs::read(root.join(&path))?;
    let image = image::load_from_memory_with_format(&stored, ImageFormat::WebP)?;
    assert_eq!((image.width(), image.height()), (1600, 800));
    let served = admin.get(&format!("/media/{path}")).await?;
    assert_eq!(
        served
            .headers
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("image/webp")
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn corrupt_images_are_rejected_without_leaving_files(pool: PgPool) -> TestResult {
    let (mut admin, root) = admin_app(&pool).await?;
    let mut broken = jpeg(40, 40)?;
    broken.truncate(30);
    let rejected = admin
        .post_multipart(
            "/admin/testimonials/new",
            &TESTIMONIAL_FIELDS,
            Some(("photo", &broken)),
        )
        .await?;
    assert!(
        rejected
            .body
            .contains("Gambar rusak atau tidak bisa dibaca")
    );
    assert!(!root.join("testimonials").exists());
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn replacing_and_deleting_assets_removes_files(pool: PgPool) -> TestResult {
    let (mut admin, root) = admin_app(&pool).await?;
    let first = jpeg(80, 80)?;
    admin
        .post_multipart(
            "/admin/settings/general",
            &[("site.name", "Pembantu")],
            Some(("site.logo", &first)),
        )
        .await?;
    let old_logo: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'site.logo'")
        .fetch_one(&pool)
        .await?;
    assert!(root.join(&old_logo).exists());
    let second = jpeg(90, 90)?;
    admin
        .post_multipart(
            "/admin/settings/general",
            &[("site.name", "Pembantu")],
            Some(("site.logo", &second)),
        )
        .await?;
    assert!(!root.join(&old_logo).exists());

    admin
        .post_multipart(
            "/admin/testimonials/new",
            &TESTIMONIAL_FIELDS,
            Some(("photo", &first)),
        )
        .await?;
    let photo = testimonial_photo(&pool)
        .await?
        .ok_or("foto tidak tersimpan")?;
    let id: i64 = sqlx::query_scalar("SELECT id FROM testimonials ORDER BY id DESC LIMIT 1")
        .fetch_one(&pool)
        .await?;
    admin
        .post_form(&format!("/admin/testimonials/{id}/delete"), &[])
        .await?;
    assert!(!root.join(&photo).exists());
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn sweeper_removes_only_unreferenced_files(pool: PgPool) -> TestResult {
    let (mut admin, root) = admin_app(&pool).await?;
    let photo = jpeg(60, 60)?;
    admin
        .post_multipart(
            "/admin/testimonials/new",
            &TESTIMONIAL_FIELDS,
            Some(("photo", &photo)),
        )
        .await?;
    let kept = testimonial_photo(&pool)
        .await?
        .ok_or("foto tidak tersimpan")?;
    let orphans = [
        "testimonials/yatim.webp",
        "workers/yatim.webp",
        "proofs/yatim.pdf",
    ];
    for orphan in orphans {
        let path = root.join(orphan);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, b"sisa")?;
    }
    let state = admin.state()?;
    assert_eq!(sweep_orphans(&state, Duration::from_secs(3600)).await?, 0);
    assert_eq!(sweep_orphans(&state, Duration::ZERO).await?, orphans.len());
    for orphan in orphans {
        assert!(!root.join(orphan).exists(), "{orphan} harus terhapus");
    }
    assert!(root.join(&kept).exists());
    Ok(())
}
