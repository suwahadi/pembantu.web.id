use domain::money::MoneyIdr;
use domain::role::Role;
use domain::worker::{AreaDraft, Gender, PricingDraft, PricingType, SkillChoice, WorkerDraft};
use sqlx::{PgPool, Postgres, Transaction};

use crate::error::DbError;

struct CategorySeed {
    code: &'static str,
    name: &'static str,
    slug: &'static str,
    description: &'static str,
    icon: &'static str,
    skills: [&'static str; 5],
}

struct LocationSeed {
    city: &'static str,
    slug: &'static str,
    province: &'static str,
}

const CATEGORIES: [CategorySeed; 5] = [
    CategorySeed {
        code: "ART",
        name: "ART / PRT",
        slug: "art-prt",
        description: "Asisten Rumah Tangga / Pembantu Rumah Tangga",
        icon: "home",
        skills: [
            "Membersihkan Rumah",
            "Mencuci Pakaian",
            "Memasak Makanan",
            "Mengurus Taman",
            "Mengelola Keuangan Rumah",
        ],
    },
    CategorySeed {
        code: "BABYSITTER",
        name: "Babysitter",
        slug: "babysitter",
        description: "Perawatan Anak dan Bayi",
        icon: "baby",
        skills: [
            "Perawatan Bayi",
            "Pendampingan Belajar",
            "Kesehatan Anak",
            "Nutrisi Anak",
            "Pertumbuhan Perkembangan",
        ],
    },
    CategorySeed {
        code: "ELDERCARE",
        name: "Perawat Lansia",
        slug: "perawat-lansia",
        description: "Perawatan dan Pendampingan Lansia",
        icon: "heart",
        skills: [
            "Kesehatan Umum",
            "Penanganan Penyakit Kronis",
            "Mobilitas & Rehabilitasi",
            "Nutrisi Lansia",
            "Kesehatan Mental Lansia",
        ],
    },
    CategorySeed {
        code: "GARDENER",
        name: "Tukang Kebun",
        slug: "tukang-kebun",
        description: "Layanan Berkebun dan Perawatan Taman",
        icon: "plant",
        skills: [
            "Penanaman Tumbuhan",
            "Perawatan Tanaman",
            "Pemangkasan",
            "Sistem Irigasi",
            "Desain Taman",
        ],
    },
    CategorySeed {
        code: "DRIVER",
        name: "Sopir",
        slug: "sopir",
        description: "Jasa Pengemudi Pribadi dan Keluarga",
        icon: "car",
        skills: [
            "Berkendara Aman",
            "Pengetahuan Rute",
            "Perbaikan Mesin Dasar",
            "Perawatan Kendaraan",
            "Protokol Keselamatan",
        ],
    },
];

const LOCATIONS: [LocationSeed; 10] = [
    LocationSeed {
        city: "Jakarta Pusat",
        slug: "jakarta-pusat",
        province: "DKI Jakarta",
    },
    LocationSeed {
        city: "Jakarta Selatan",
        slug: "jakarta-selatan",
        province: "DKI Jakarta",
    },
    LocationSeed {
        city: "Jakarta Barat",
        slug: "jakarta-barat",
        province: "DKI Jakarta",
    },
    LocationSeed {
        city: "Jakarta Timur",
        slug: "jakarta-timur",
        province: "DKI Jakarta",
    },
    LocationSeed {
        city: "Jakarta Utara",
        slug: "jakarta-utara",
        province: "DKI Jakarta",
    },
    LocationSeed {
        city: "Bogor",
        slug: "bogor",
        province: "Jawa Barat",
    },
    LocationSeed {
        city: "Depok",
        slug: "depok",
        province: "Jawa Barat",
    },
    LocationSeed {
        city: "Bekasi",
        slug: "bekasi",
        province: "Jawa Barat",
    },
    LocationSeed {
        city: "Tangerang",
        slug: "tangerang",
        province: "Banten",
    },
    LocationSeed {
        city: "Tangerang Selatan",
        slug: "tangerang-selatan",
        province: "Banten",
    },
];

pub async fn master_data(pool: &PgPool) -> Result<(), DbError> {
    let mut tx = pool.begin().await?;
    seed_roles(&mut tx).await?;
    for (position, category) in CATEGORIES.iter().enumerate() {
        seed_category(&mut tx, category, position).await?;
    }
    for location in &LOCATIONS {
        seed_location(&mut tx, location).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn seed_roles(tx: &mut Transaction<'_, Postgres>) -> Result<(), sqlx::Error> {
    for role in Role::ALL {
        sqlx::query!(
            "INSERT INTO roles (code, label) VALUES ($1, $2)
             ON CONFLICT (code) DO UPDATE SET label = EXCLUDED.label",
            role.code(),
            role.label()
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn seed_category(
    tx: &mut Transaction<'_, Postgres>,
    category: &CategorySeed,
    position: usize,
) -> Result<(), sqlx::Error> {
    let sort_order = i32::try_from(position).unwrap_or(i32::MAX);
    let category_id = sqlx::query_scalar!(
        "INSERT INTO service_categories (code, name, slug, description, icon, sort_order)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (code) DO UPDATE SET name = EXCLUDED.name, description = EXCLUDED.description,
             icon = EXCLUDED.icon, sort_order = EXCLUDED.sort_order
         RETURNING id",
        category.code,
        category.name,
        category.slug,
        category.description,
        category.icon,
        sort_order
    )
    .fetch_one(&mut **tx)
    .await?;
    for (skill_position, skill) in category.skills.iter().enumerate() {
        let skill_order = i32::try_from(skill_position).unwrap_or(i32::MAX);
        sqlx::query!(
            "INSERT INTO service_skills (category_id, name, sort_order) VALUES ($1, $2, $3)
             ON CONFLICT (category_id, name) DO UPDATE SET sort_order = EXCLUDED.sort_order",
            category_id,
            skill,
            skill_order
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn seed_location(
    tx: &mut Transaction<'_, Postgres>,
    location: &LocationSeed,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO locations (city, slug, province) VALUES ($1, $2, $3)
         ON CONFLICT (slug) DO UPDATE SET city = EXCLUDED.city, province = EXCLUDED.province",
        location.city,
        location.slug,
        location.province
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

struct DemoWorker {
    name: &'static str,
    gender: Gender,
    category_code: &'static str,
    experience_years: i32,
    location_slugs: [&'static str; 2],
    monthly_price: i64,
    daily_price: i64,
    rating: &'static str,
    reviews: i32,
    bio: &'static str,
}

const DEMO_AGENCY_EMAIL: &str = "agency@demo.pembantu.web.id";
const DEMO_AGENCY_PHONE: &str = "081311110000";

const DEMO_WORKERS: [DemoWorker; 8] = [
    DemoWorker {
        name: "Siti Aminah",
        gender: Gender::Female,
        category_code: "ART",
        experience_years: 7,
        location_slugs: ["jakarta-selatan", "depok"],
        monthly_price: 3_500_000,
        daily_price: 175_000,
        rating: "4.8",
        reviews: 32,
        bio: "Terbiasa mengurus rumah keluarga besar, rapi, dan bisa memasak masakan rumahan.",
    },
    DemoWorker {
        name: "Dewi Lestari",
        gender: Gender::Female,
        category_code: "BABYSITTER",
        experience_years: 5,
        location_slugs: ["jakarta-barat", "tangerang"],
        monthly_price: 4_200_000,
        daily_price: 220_000,
        rating: "4.9",
        reviews: 41,
        bio: "Berpengalaman merawat bayi dan balita, memahami MPASI dan stimulasi tumbuh kembang.",
    },
    DemoWorker {
        name: "Rina Wulandari",
        gender: Gender::Female,
        category_code: "ELDERCARE",
        experience_years: 9,
        location_slugs: ["jakarta-timur", "bekasi"],
        monthly_price: 5_000_000,
        daily_price: 260_000,
        rating: "4.7",
        reviews: 18,
        bio: "Lulusan pelatihan caregiver, terbiasa mendampingi lansia dengan diabetes dan pasca stroke.",
    },
    DemoWorker {
        name: "Agus Salim",
        gender: Gender::Male,
        category_code: "DRIVER",
        experience_years: 12,
        location_slugs: ["jakarta-pusat", "jakarta-selatan"],
        monthly_price: 4_800_000,
        daily_price: 250_000,
        rating: "4.6",
        reviews: 27,
        bio: "Sopir keluarga dengan SIM A aktif, hafal rute Jabodetabek, dan menjaga kebersihan kendaraan.",
    },
    DemoWorker {
        name: "Bambang Hartono",
        gender: Gender::Male,
        category_code: "GARDENER",
        experience_years: 15,
        location_slugs: ["bogor", "depok"],
        monthly_price: 3_200_000,
        daily_price: 160_000,
        rating: "4.5",
        reviews: 12,
        bio: "Merawat taman rumah dan kebun, paham pemupukan, pemangkasan, dan sistem irigasi tetes.",
    },
    DemoWorker {
        name: "Yuni Rahayu",
        gender: Gender::Female,
        category_code: "ART",
        experience_years: 3,
        location_slugs: ["tangerang-selatan", "jakarta-selatan"],
        monthly_price: 3_000_000,
        daily_price: 150_000,
        rating: "4.4",
        reviews: 9,
        bio: "Cekatan membersihkan rumah, mencuci, dan menyetrika. Bersedia menginap.",
    },
    DemoWorker {
        name: "Maria Ulfa",
        gender: Gender::Female,
        category_code: "BABYSITTER",
        experience_years: 8,
        location_slugs: ["jakarta-utara", "jakarta-pusat"],
        monthly_price: 4_600_000,
        daily_price: 240_000,
        rating: "4.9",
        reviews: 53,
        bio: "Pengasuh anak usia sekolah, bisa mendampingi belajar dan antar jemput sekolah.",
    },
    DemoWorker {
        name: "Sri Mulyani",
        gender: Gender::Female,
        category_code: "ELDERCARE",
        experience_years: 6,
        location_slugs: ["bekasi", "jakarta-timur"],
        monthly_price: 4_700_000,
        daily_price: 245_000,
        rating: "4.6",
        reviews: 15,
        bio: "Sabar dan telaten, terbiasa membantu mobilitas, terapi ringan, dan jadwal obat lansia.",
    },
];

pub async fn demo_data(pool: &PgPool, agency_password_hash: &str) -> Result<bool, DbError> {
    let existing = sqlx::query_scalar!(
        "SELECT id FROM users WHERE email = $1::text",
        DEMO_AGENCY_EMAIL
    )
    .fetch_optional(pool)
    .await?;
    if existing.is_some() {
        return Ok(false);
    }
    let user_id = crate::users::create_with_role(
        pool,
        "Agency Demo",
        DEMO_AGENCY_EMAIL,
        DEMO_AGENCY_PHONE,
        agency_password_hash,
        Role::Agency,
    )
    .await
    .map_err(|error| DbError::InvalidData(error.to_string()))?;
    let agency_id = sqlx::query_scalar!(
        "INSERT INTO agencies (user_id, company_name, description, phone, verification_status, verified_at)
         VALUES ($1, 'Amanah Jaya Mandiri', 'Penyalur tenaga kerja rumah tangga terpercaya sejak 2012.', $2, 'verified', now())
         RETURNING id",
        user_id,
        DEMO_AGENCY_PHONE
    )
    .fetch_one(pool)
    .await?;
    let bank_id = sqlx::query_scalar!(
        "INSERT INTO bank_accounts (agency_id, bank_code, bank_name, account_no, account_name, verified_status, verified_at)
         VALUES ($1, 'bca', 'BCA', '1234567890', 'Amanah Jaya Mandiri', 'verified', now()) RETURNING id",
        agency_id
    )
    .fetch_one(pool)
    .await?;
    sqlx::query!(
        "UPDATE agencies SET primary_bank_account_id = $2 WHERE id = $1",
        agency_id,
        bank_id
    )
    .execute(pool)
    .await?;
    for worker in &DEMO_WORKERS {
        seed_demo_worker(pool, agency_id, user_id, worker).await?;
    }
    Ok(true)
}

async fn seed_demo_worker(
    pool: &PgPool,
    agency_id: i64,
    user_id: i64,
    worker: &DemoWorker,
) -> Result<(), DbError> {
    let category_id = sqlx::query_scalar!(
        "SELECT id FROM service_categories WHERE code = $1",
        worker.category_code
    )
    .fetch_one(pool)
    .await?;
    let skills = sqlx::query_scalar!(
        "SELECT id FROM service_skills WHERE category_id = $1 ORDER BY sort_order LIMIT 3",
        category_id
    )
    .fetch_all(pool)
    .await?;
    let mut areas = Vec::new();
    for (index, slug) in worker.location_slugs.iter().enumerate() {
        let location_id = sqlx::query_scalar!("SELECT id FROM locations WHERE slug = $1", slug)
            .fetch_one(pool)
            .await?;
        areas.push(AreaDraft {
            location_id,
            radius_km: 10,
            additional_fee: if index == 0 {
                MoneyIdr::ZERO
            } else {
                demo_money(50_000)?
            },
            notes: None,
            is_primary: index == 0,
        });
    }
    let draft = WorkerDraft {
        name: worker.name.to_owned(),
        gender: Some(worker.gender),
        birth_date: None,
        category_id,
        bio: Some(worker.bio.to_owned()),
        experience_years: worker.experience_years,
        is_available: true,
        is_active: true,
        skills: skills
            .iter()
            .enumerate()
            .map(|(index, skill_id)| SkillChoice {
                skill_id: *skill_id,
                is_primary: index == 0,
            })
            .collect(),
        pricings: vec![
            demo_pricing(PricingType::Monthly, worker.monthly_price, true)?,
            demo_pricing(PricingType::Daily, worker.daily_price, false)?,
        ],
        areas,
    };
    let public_id = crate::workers::create(pool, agency_id, user_id, &draft, None).await?;
    sqlx::query!(
        "UPDATE workers SET verification_status = 'verified', verified_at = now(), rating = $2::text::numeric,
                total_reviews = $3
         WHERE public_id = $1",
        public_id,
        worker.rating,
        worker.reviews
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn demo_pricing(
    pricing_type: PricingType,
    price: i64,
    is_default: bool,
) -> Result<PricingDraft, DbError> {
    Ok(PricingDraft {
        pricing_type,
        price: demo_money(price)?,
        min_order: MoneyIdr::ZERO,
        min_duration: None,
        max_duration: None,
        description: None,
        is_default,
    })
}

fn demo_money(amount: i64) -> Result<MoneyIdr, DbError> {
    MoneyIdr::new(amount).map_err(|error| DbError::InvalidData(error.to_string()))
}

pub fn category_code_for_slug(slug: &str) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .find(|category| category.slug == slug)
        .map(|category| category.code)
}
