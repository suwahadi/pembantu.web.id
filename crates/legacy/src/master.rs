use std::collections::HashSet;

use db::import::{CategoryRecord, LocationRecord, SkillRecord};

use crate::issues::IssueLog;
use crate::source::{LegacyCategory, LegacyLocation, LegacySkill};
use crate::time::LegacyClock;

pub const LOCATIONS: &str = "locations";
pub const CATEGORIES: &str = "service_categories";
pub const SKILLS: &str = "service_skills";

pub fn slugify(value: &str) -> String {
    let mut slug = String::with_capacity(value.len());
    for character in value.trim().to_lowercase().chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

pub fn locations(
    rows: &[LegacyLocation],
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<LocationRecord> {
    let mut taken = HashSet::new();
    rows.iter()
        .map(|row| {
            let base = row
                .slug
                .as_deref()
                .map(slugify)
                .filter(|slug| !slug.is_empty())
                .unwrap_or_else(|| slugify(&row.city));
            let slug = if taken.contains(&base) || base.is_empty() {
                let unique = format!("{base}-{}", row.id).trim_matches('-').to_owned();
                issues.adjusted(LOCATIONS, row.id, format!("slug diganti menjadi {unique}"));
                unique
            } else {
                base
            };
            taken.insert(slug.clone());
            LocationRecord {
                id: row.id,
                city: row.city.trim().to_owned(),
                slug,
                stamps: clock.stamps(row.created_at, row.updated_at),
            }
        })
        .collect()
}

pub fn category_code(row: &LegacyCategory) -> String {
    row.code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
        .or_else(|| db::seed::category_code_for_slug(&row.slug).map(str::to_owned))
        .unwrap_or_else(|| row.slug.to_uppercase().replace('-', "_"))
}

pub fn categories(rows: &[LegacyCategory], clock: &LegacyClock) -> Vec<CategoryRecord> {
    rows.iter()
        .map(|row| CategoryRecord {
            id: row.id,
            code: category_code(row),
            name: row.name.trim().to_owned(),
            slug: row.slug.clone(),
            description: row.description.clone(),
            icon: row.icon.clone(),
            sort_order: row.sort_order,
            is_active: row.is_active,
            stamps: clock.stamps(row.created_at, row.updated_at),
        })
        .collect()
}

pub fn skills(
    rows: &[LegacySkill],
    category_ids: &HashSet<i64>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<SkillRecord> {
    rows.iter()
        .filter(|row| {
            let known = category_ids.contains(&row.category_id);
            if !known {
                issues.skipped(SKILLS, row.id, "kategori tidak ditemukan");
            }
            known
        })
        .map(|row| SkillRecord {
            id: row.id,
            category_id: row.category_id,
            name: row.name.trim().to_owned(),
            sort_order: row.sort_order,
            is_active: row.is_active,
            stamps: clock.stamps(row.created_at, row.updated_at),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn location(id: i64, city: &str, slug: Option<&str>) -> LegacyLocation {
        LegacyLocation {
            id,
            city: city.to_owned(),
            slug: slug.map(str::to_owned),
            created_at: None,
            updated_at: None,
        }
    }

    #[test]
    fn slugifies_city_names() {
        assert_eq!(slugify("Jakarta  Selatan "), "jakarta-selatan");
        assert_eq!(slugify("Kab. Bogor (Barat)"), "kab-bogor-barat");
    }

    #[test]
    fn fills_missing_and_duplicate_slugs() {
        let clock = LegacyClock::new(Utc::now());
        let mut issues = IssueLog::default();
        let rows = [
            location(1, "Depok", None),
            location(2, "Depok", Some("depok")),
        ];
        let records = locations(&rows, &clock, &mut issues);
        let slugs: Vec<&str> = records.iter().map(|record| record.slug.as_str()).collect();
        assert_eq!(slugs, ["depok", "depok-2"]);
        assert_eq!(issues.iter().count(), 1);
    }

    #[test]
    fn derives_category_code_from_known_slug() {
        let row = LegacyCategory {
            id: 1,
            code: None,
            name: "Sopir".to_owned(),
            slug: "sopir".to_owned(),
            description: None,
            icon: None,
            sort_order: 1,
            is_active: true,
            created_at: None,
            updated_at: None,
        };
        assert_eq!(category_code(&row), "DRIVER");
        let custom = LegacyCategory {
            slug: "tukang-masak".to_owned(),
            ..row
        };
        assert_eq!(category_code(&custom), "TUKANG_MASAK");
    }
}
