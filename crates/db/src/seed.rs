use domain::role::Role;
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
