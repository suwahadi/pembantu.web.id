use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;

use chrono::{Datelike, NaiveDate};

use crate::money::MoneyIdr;
use crate::validation::{FieldErrors, char_count};

pub const NAME_MIN: usize = 2;
pub const NAME_MAX: usize = 120;
pub const BIO_MAX: usize = 4000;
pub const NOTE_MAX: usize = 500;
pub const EXPERIENCE_MAX: i32 = 60;
pub const MIN_AGE: i32 = 17;
pub const MAX_AGE: i32 = 75;
pub const MAX_SKILLS: usize = 15;
pub const MAX_AREAS: usize = 10;
pub const RADIUS_MAX_KM: i32 = 100;
pub const DEFAULT_RADIUS_KM: i32 = 5;
pub const PUBLIC_ID_LENGTH: usize = 8;
pub const INITIALS_MAX: usize = 2;
pub const EXCERPT_MAX_CHARS: usize = 90;
const ELLIPSIS: char = '…';
const PUBLIC_ID_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PricingType {
    Hourly,
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("nilai tidak dikenal: {0}")]
pub struct UnknownValue(pub String);

impl PricingType {
    pub const ALL: [PricingType; 4] = [
        PricingType::Hourly,
        PricingType::Daily,
        PricingType::Weekly,
        PricingType::Monthly,
    ];

    pub fn code(self) -> &'static str {
        match self {
            PricingType::Hourly => "hourly",
            PricingType::Daily => "daily",
            PricingType::Weekly => "weekly",
            PricingType::Monthly => "monthly",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PricingType::Hourly => "Per Jam",
            PricingType::Daily => "Harian",
            PricingType::Weekly => "Mingguan",
            PricingType::Monthly => "Bulanan",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            PricingType::Hourly => "jam",
            PricingType::Daily => "hari",
            PricingType::Weekly => "minggu",
            PricingType::Monthly => "bulan",
        }
    }
}

impl fmt::Display for PricingType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for PricingType {
    type Err = UnknownValue;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        PricingType::ALL
            .into_iter()
            .find(|kind| kind.code() == value)
            .ok_or_else(|| UnknownValue(value.to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    Male,
    Female,
}

impl Gender {
    pub fn code(self) -> &'static str {
        match self {
            Gender::Male => "male",
            Gender::Female => "female",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Gender::Male => "Laki-laki",
            Gender::Female => "Perempuan",
        }
    }
}

impl FromStr for Gender {
    type Err = UnknownValue;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "male" => Ok(Gender::Male),
            "female" => Ok(Gender::Female),
            other => Err(UnknownValue(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PricingRowInput {
    pub pricing_type: String,
    pub price: String,
    pub min_order: String,
    pub min_duration: String,
    pub max_duration: String,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct AreaRowInput {
    pub location_id: String,
    pub radius_km: String,
    pub additional_fee: String,
    pub notes: String,
}

#[derive(Debug, Clone, Default)]
pub struct WorkerInput {
    pub name: String,
    pub gender: String,
    pub birth_date: String,
    pub category_id: String,
    pub bio: String,
    pub experience_years: String,
    pub is_available: bool,
    pub is_active: bool,
    pub skill_ids: Vec<String>,
    pub primary_skill: String,
    pub pricings: Vec<PricingRowInput>,
    pub default_pricing: String,
    pub areas: Vec<AreaRowInput>,
    pub primary_area: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillChoice {
    pub skill_id: i64,
    pub is_primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricingDraft {
    pub pricing_type: PricingType,
    pub price: MoneyIdr,
    pub min_order: MoneyIdr,
    pub min_duration: Option<i32>,
    pub max_duration: Option<i32>,
    pub description: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaDraft {
    pub location_id: i64,
    pub radius_km: i32,
    pub additional_fee: MoneyIdr,
    pub notes: Option<String>,
    pub is_primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerDraft {
    pub name: String,
    pub gender: Option<Gender>,
    pub birth_date: Option<NaiveDate>,
    pub category_id: i64,
    pub bio: Option<String>,
    pub experience_years: i32,
    pub is_available: bool,
    pub is_active: bool,
    pub skills: Vec<SkillChoice>,
    pub pricings: Vec<PricingDraft>,
    pub areas: Vec<AreaDraft>,
}

#[derive(Debug, Clone, Copy)]
pub struct WorkerOptions<'a> {
    pub today: NaiveDate,
    pub category_ids: &'a [i64],
    pub category_skill_ids: &'a [i64],
    pub location_ids: &'a [i64],
}

impl WorkerDraft {
    pub fn primary_location_id(&self) -> Option<i64> {
        self.areas
            .iter()
            .find(|area| area.is_primary)
            .map(|area| area.location_id)
    }

    pub fn min_price(&self) -> MoneyIdr {
        self.pricings
            .iter()
            .map(|pricing| pricing.price)
            .min()
            .unwrap_or(MoneyIdr::ZERO)
    }
}

impl WorkerInput {
    pub fn validate(&self, options: WorkerOptions<'_>) -> Result<WorkerDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let name = self.name.trim().to_owned();
        let name_length = char_count(&name);
        if !(NAME_MIN..=NAME_MAX).contains(&name_length) {
            errors.add("name", "Nama wajib diisi, 2 sampai 120 karakter");
        }
        let gender = parse_optional::<Gender>(
            &self.gender,
            "gender",
            "Pilih jenis kelamin yang valid",
            &mut errors,
        );
        let birth_date = check_birth_date(&self.birth_date, options.today, &mut errors);
        let category_id = check_category(&self.category_id, options.category_ids, &mut errors);
        let bio = optional_text(&self.bio);
        if bio.as_deref().map_or(0, char_count) > BIO_MAX {
            errors.add("bio", "Deskripsi maksimal 4000 karakter");
        }
        let experience_years = check_experience(&self.experience_years, &mut errors);
        let skills = check_skills(self, options.category_skill_ids, &mut errors);
        let pricings = check_pricings(&self.pricings, &self.default_pricing, &mut errors);
        let areas = check_areas(
            &self.areas,
            &self.primary_area,
            options.location_ids,
            &mut errors,
        );
        errors.into_result(WorkerDraft {
            name,
            gender,
            birth_date,
            category_id,
            bio,
            experience_years,
            is_available: self.is_available,
            is_active: self.is_active,
            skills,
            pricings,
            areas,
        })
    }
}

fn optional_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn parse_optional<T: FromStr>(
    raw: &str,
    field: &'static str,
    message: &str,
    errors: &mut FieldErrors,
) -> Option<T> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = trimmed.parse::<T>().ok();
    if parsed.is_none() {
        errors.add(field, message);
    }
    parsed
}

fn check_birth_date(raw: &str, today: NaiveDate, errors: &mut FieldErrors) -> Option<NaiveDate> {
    let date = parse_optional::<NaiveDate>(
        raw,
        "birth_date",
        "Format tanggal lahir tidak valid",
        errors,
    )?;
    let age = age_on(date, today);
    if !(MIN_AGE..=MAX_AGE).contains(&age) {
        errors.add(
            "birth_date",
            "Usia tenaga kerja harus antara 17 dan 75 tahun",
        );
    }
    Some(date)
}

fn age_on(birth_date: NaiveDate, today: NaiveDate) -> i32 {
    let had_birthday = (today.month(), today.day()) >= (birth_date.month(), birth_date.day());
    today.year() - birth_date.year() - i32::from(!had_birthday)
}

fn check_category(raw: &str, allowed: &[i64], errors: &mut FieldErrors) -> i64 {
    match raw.trim().parse::<i64>() {
        Ok(id) if allowed.contains(&id) => id,
        _ => {
            errors.add("category_id", "Pilih kategori jasa");
            0
        }
    }
}

fn check_experience(raw: &str, errors: &mut FieldErrors) -> i32 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0;
    }
    match trimmed.parse::<i32>() {
        Ok(years) if (0..=EXPERIENCE_MAX).contains(&years) => years,
        _ => {
            errors.add("experience_years", "Pengalaman harus 0 sampai 60 tahun");
            0
        }
    }
}

fn check_skills(
    input: &WorkerInput,
    category_skill_ids: &[i64],
    errors: &mut FieldErrors,
) -> Vec<SkillChoice> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for raw in &input.skill_ids {
        match raw.trim().parse::<i64>() {
            Ok(id) if category_skill_ids.contains(&id) => {
                if seen.insert(id) {
                    ids.push(id);
                }
            }
            _ => errors.add("skills", "Skill harus sesuai dengan kategori yang dipilih"),
        }
    }
    if ids.len() > MAX_SKILLS {
        errors.add("skills", "Maksimal 15 skill");
    }
    let primary = input.primary_skill.trim().parse::<i64>().ok();
    ids.into_iter()
        .map(|skill_id| SkillChoice {
            skill_id,
            is_primary: primary == Some(skill_id),
        })
        .collect()
}

fn check_pricings(
    rows: &[PricingRowInput],
    default_index: &str,
    errors: &mut FieldErrors,
) -> Vec<PricingDraft> {
    if rows.is_empty() {
        errors.add("pricings", "Tambahkan minimal satu skema harga");
        return Vec::new();
    }
    let default_index = selected_index(default_index, rows.len());
    let mut seen = HashSet::new();
    let mut drafts = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let position = index + 1;
        let Ok(pricing_type) = row.pricing_type.parse::<PricingType>() else {
            errors.add(
                "pricings",
                format!("Pilih jenis skema harga pada baris {position}"),
            );
            continue;
        };
        if !seen.insert(pricing_type) {
            errors.add(
                "pricings",
                format!("Skema {} hanya boleh satu kali", pricing_type.label()),
            );
        }
        let price = match MoneyIdr::parse(&row.price) {
            Ok(price) if !price.is_zero() => price,
            _ => {
                errors.add(
                    "pricings",
                    format!("Harga pada baris {position} harus lebih dari 0"),
                );
                MoneyIdr::ZERO
            }
        };
        let min_order = optional_money(
            &row.min_order,
            "pricings",
            position,
            "Minimal order",
            errors,
        );
        let min_duration = optional_positive(&row.min_duration, position, "Durasi minimal", errors);
        let max_duration =
            optional_positive(&row.max_duration, position, "Durasi maksimal", errors);
        if let (Some(min), Some(max)) = (min_duration, max_duration)
            && min > max
        {
            errors.add(
                "pricings",
                format!("Durasi minimal pada baris {position} melebihi durasi maksimal"),
            );
        }
        let description = optional_text(&row.description);
        if description.as_deref().map_or(0, char_count) > NOTE_MAX {
            errors.add(
                "pricings",
                format!("Keterangan pada baris {position} maksimal 500 karakter"),
            );
        }
        drafts.push(PricingDraft {
            pricing_type,
            price,
            min_order,
            min_duration,
            max_duration,
            description,
            is_default: index == default_index,
        });
    }
    drafts
}

fn check_areas(
    rows: &[AreaRowInput],
    primary_index: &str,
    location_ids: &[i64],
    errors: &mut FieldErrors,
) -> Vec<AreaDraft> {
    if rows.is_empty() {
        errors.add("areas", "Tambahkan minimal satu area layanan");
        return Vec::new();
    }
    if rows.len() > MAX_AREAS {
        errors.add("areas", "Maksimal 10 area layanan");
    }
    let primary_index = selected_index(primary_index, rows.len());
    let mut seen = HashSet::new();
    let mut drafts = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let position = index + 1;
        let location_id = match row.location_id.trim().parse::<i64>() {
            Ok(id) if location_ids.contains(&id) => id,
            _ => {
                errors.add("areas", format!("Pilih lokasi pada baris {position}"));
                continue;
            }
        };
        if !seen.insert(location_id) {
            errors.add("areas", "Lokasi area layanan tidak boleh sama");
        }
        let radius_km = match row.radius_km.trim() {
            "" => DEFAULT_RADIUS_KM,
            raw => match raw.parse::<i32>() {
                Ok(radius) if (0..=RADIUS_MAX_KM).contains(&radius) => radius,
                _ => {
                    errors.add(
                        "areas",
                        format!("Radius pada baris {position} harus 0 sampai 100 km"),
                    );
                    DEFAULT_RADIUS_KM
                }
            },
        };
        let additional_fee = optional_money(
            &row.additional_fee,
            "areas",
            position,
            "Biaya tambahan",
            errors,
        );
        let notes = optional_text(&row.notes);
        if notes.as_deref().map_or(0, char_count) > NOTE_MAX {
            errors.add(
                "areas",
                format!("Catatan pada baris {position} maksimal 500 karakter"),
            );
        }
        drafts.push(AreaDraft {
            location_id,
            radius_km,
            additional_fee,
            notes,
            is_primary: index == primary_index,
        });
    }
    drafts
}

fn selected_index(raw: &str, len: usize) -> usize {
    raw.trim()
        .parse::<usize>()
        .ok()
        .filter(|index| *index < len)
        .unwrap_or(0)
}

fn optional_money(
    raw: &str,
    field: &'static str,
    position: usize,
    label: &str,
    errors: &mut FieldErrors,
) -> MoneyIdr {
    if raw.trim().is_empty() {
        return MoneyIdr::ZERO;
    }
    MoneyIdr::parse(raw).unwrap_or_else(|_| {
        errors.add(field, format!("{label} pada baris {position} tidak valid"));
        MoneyIdr::ZERO
    })
}

fn optional_positive(
    raw: &str,
    position: usize,
    label: &str,
    errors: &mut FieldErrors,
) -> Option<i32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.parse::<i32>() {
        Ok(value) if value > 0 => Some(value),
        _ => {
            errors.add(
                "pricings",
                format!("{label} pada baris {position} harus angka positif"),
            );
            None
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IdentitySnapshot<'a> {
    pub name: &'a str,
    pub category_id: i64,
    pub photo_path: Option<&'a str>,
}

pub fn requires_reverification(before: IdentitySnapshot<'_>, after: IdentitySnapshot<'_>) -> bool {
    before.name != after.name
        || before.category_id != after.category_id
        || before.photo_path != after.photo_path
}

pub fn name_initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(INITIALS_MAX)
        .flat_map(char::to_uppercase)
        .collect()
}

pub fn excerpt(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_owned();
    }
    let cut: String = trimmed.chars().take(max_chars).collect();
    let boundary = cut.rfind(char::is_whitespace).unwrap_or(cut.len());
    let mut short = cut[..boundary]
        .trim_end_matches([',', '.', ';', ':'])
        .to_owned();
    short.push(ELLIPSIS);
    short
}

pub fn generate_public_id() -> String {
    (0..PUBLIC_ID_LENGTH)
        .map(|_| {
            let index = rand::random_range(0..PUBLIC_ID_ALPHABET.len());
            PUBLIC_ID_ALPHABET
                .get(index)
                .copied()
                .map_or('a', char::from)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATEGORIES: [i64; 2] = [1, 2];
    const SKILLS: [i64; 3] = [10, 11, 12];
    const LOCATIONS: [i64; 3] = [100, 101, 102];

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 29).unwrap_or_default()
    }

    fn options() -> WorkerOptions<'static> {
        WorkerOptions {
            today: today(),
            category_ids: &CATEGORIES,
            category_skill_ids: &SKILLS,
            location_ids: &LOCATIONS,
        }
    }

    fn valid_input() -> WorkerInput {
        WorkerInput {
            name: " Siti Aminah ".into(),
            gender: "female".into(),
            birth_date: "1990-05-10".into(),
            category_id: "1".into(),
            bio: "Berpengalaman merawat rumah".into(),
            experience_years: "5".into(),
            is_available: true,
            is_active: true,
            skill_ids: vec!["10".into(), "11".into(), "10".into()],
            primary_skill: "11".into(),
            pricings: vec![
                PricingRowInput {
                    pricing_type: "monthly".into(),
                    price: "3.500.000".into(),
                    ..Default::default()
                },
                PricingRowInput {
                    pricing_type: "daily".into(),
                    price: "150000".into(),
                    min_duration: "2".into(),
                    max_duration: "30".into(),
                    ..Default::default()
                },
            ],
            default_pricing: "0".into(),
            areas: vec![
                AreaRowInput {
                    location_id: "100".into(),
                    ..Default::default()
                },
                AreaRowInput {
                    location_id: "101".into(),
                    radius_km: "10".into(),
                    additional_fee: "50.000".into(),
                    ..Default::default()
                },
            ],
            primary_area: "1".into(),
        }
    }

    #[test]
    fn builds_draft_from_valid_input() -> Result<(), FieldErrors> {
        let draft = valid_input().validate(options())?;
        assert_eq!(draft.name, "Siti Aminah");
        assert_eq!(draft.gender, Some(Gender::Female));
        assert_eq!(draft.skills.len(), 2);
        assert!(
            draft
                .skills
                .iter()
                .any(|s| s.skill_id == 11 && s.is_primary)
        );
        assert_eq!(
            draft.min_price(),
            MoneyIdr::new(150_000).unwrap_or_default()
        );
        assert_eq!(draft.primary_location_id(), Some(101));
        assert!(draft.pricings.first().is_some_and(|p| p.is_default));
        assert_eq!(
            draft.areas.first().map(|a| a.radius_km),
            Some(DEFAULT_RADIUS_KM)
        );
        Ok(())
    }

    #[test]
    fn rejects_skill_outside_category_and_duplicate_pricing_type() {
        let mut input = valid_input();
        input.skill_ids.push("99".into());
        if let Some(row) = input.pricings.get_mut(1) {
            row.pricing_type = "monthly".into();
        }
        let errors = input.validate(options()).err().unwrap_or_default();
        assert!(errors.get("skills").is_some());
        assert_eq!(
            errors.get("pricings"),
            Some("Skema Bulanan hanya boleh satu kali")
        );
    }

    #[test]
    fn requires_pricing_and_area() {
        let mut input = valid_input();
        input.pricings.clear();
        input.areas.clear();
        let errors = input.validate(options()).err().unwrap_or_default();
        assert!(errors.get("pricings").is_some());
        assert!(errors.get("areas").is_some());
    }

    #[test]
    fn rejects_underage_worker_and_bad_duration_range() {
        let mut input = valid_input();
        input.birth_date = "2015-01-01".into();
        if let Some(row) = input.pricings.get_mut(1) {
            row.min_duration = "40".into();
        }
        let errors = input.validate(options()).err().unwrap_or_default();
        assert!(errors.get("birth_date").is_some());
        assert!(errors.get("pricings").is_some());
    }

    #[test]
    fn falls_back_to_first_row_for_invalid_selection() -> Result<(), FieldErrors> {
        let mut input = valid_input();
        input.primary_area = "9".into();
        let draft = input.validate(options())?;
        assert_eq!(draft.primary_location_id(), Some(100));
        Ok(())
    }

    #[test]
    fn identity_changes_trigger_reverification() {
        let before = IdentitySnapshot {
            name: "Siti",
            category_id: 1,
            photo_path: Some("a.jpg"),
        };
        assert!(!requires_reverification(before, before));
        assert!(requires_reverification(
            before,
            IdentitySnapshot {
                name: "Sita",
                ..before
            }
        ));
        assert!(requires_reverification(
            before,
            IdentitySnapshot {
                photo_path: None,
                ..before
            }
        ));
    }

    #[test]
    fn initials_take_first_two_words() {
        assert_eq!(name_initials("agus salim"), "AS");
        assert_eq!(name_initials("Maria"), "M");
        assert_eq!(name_initials("  Sri  Wahyuni Lestari "), "SW");
        assert_eq!(name_initials(""), "");
    }

    #[test]
    fn excerpt_cuts_at_word_boundary() {
        assert_eq!(excerpt(" Sabar dan rapi. ", 40), "Sabar dan rapi.");
        assert_eq!(
            excerpt("Sabar, terbiasa dengan balita", 16),
            "Sabar, terbiasa…"
        );
        assert_eq!(excerpt("Bersertifikatcaregiver", 8), "Berserti…");
    }

    #[test]
    fn public_id_uses_unambiguous_alphabet() {
        let id = generate_public_id();
        assert_eq!(id.len(), PUBLIC_ID_LENGTH);
        assert!(id.bytes().all(|b| PUBLIC_ID_ALPHABET.contains(&b)));
    }
}
