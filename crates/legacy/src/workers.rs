use std::collections::{HashMap, HashSet};

use db::import::{AreaRecord, PricingRecord, WorkerRecord, WorkerSkillRecord};

use crate::accounts::known_location;
use crate::issues::IssueLog;
use crate::source::{LegacyArea, LegacyPricing, LegacyWorker, LegacyWorkerSkill};
use crate::time::LegacyClock;

pub const WORKERS: &str = "workers";
pub const WORKER_SKILLS: &str = "worker_skills";
pub const PRICINGS: &str = "worker_service_pricings";
pub const AREAS: &str = "worker_service_areas";
const AVAILABLE_STATUS: &str = "available";
const GENDERS: [&str; 2] = ["male", "female"];
const PRICING_TYPES: [&str; 4] = ["hourly", "daily", "weekly", "monthly"];
const PROFICIENCY_LEVELS: [&str; 4] = ["basic", "intermediate", "advanced", "expert"];
const DEFAULT_PROFICIENCY: &str = "basic";
const REMOTE_PHOTO_PREFIXES: [&str; 2] = ["http://", "https://"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoRequest {
    pub worker_id: i64,
    pub legacy_path: String,
}

#[derive(Debug)]
pub struct WorkerContext<'a> {
    pub agency_ids: &'a HashSet<i64>,
    pub category_ids: &'a HashSet<i64>,
    pub location_ids: &'a HashSet<i64>,
    pub clock: &'a LegacyClock,
}

#[derive(Debug)]
pub struct WorkerOutput {
    pub workers: Vec<WorkerRecord>,
    pub photos: Vec<PhotoRequest>,
}

pub fn workers(
    rows: &[LegacyWorker],
    context: &WorkerContext<'_>,
    issues: &mut IssueLog,
) -> WorkerOutput {
    let mut public_ids = HashSet::new();
    let mut output = WorkerOutput {
        workers: Vec::new(),
        photos: Vec::new(),
    };
    for row in rows {
        if !worker_importable(row, context, issues) {
            continue;
        }
        let public_id = unique_public_id(row, &mut public_ids, issues);
        if let Some(request) = photo_request(row, issues) {
            output.photos.push(request);
        }
        output.workers.push(worker_record(row, public_id, context));
    }
    output
}

fn worker_importable(
    row: &LegacyWorker,
    context: &WorkerContext<'_>,
    issues: &mut IssueLog,
) -> bool {
    let reason = if row.deleted_at.is_some() {
        Some("tenaga kerja terhapus di sistem lama")
    } else if !context.agency_ids.contains(&row.agency_id) {
        Some("agency tidak ikut diimpor")
    } else if !context.category_ids.contains(&row.category_id) {
        Some("kategori tidak ditemukan")
    } else {
        None
    };
    if let Some(reason) = reason {
        issues.skipped(WORKERS, row.id, reason);
    }
    reason.is_none()
}

fn unique_public_id(
    row: &LegacyWorker,
    taken: &mut HashSet<String>,
    issues: &mut IssueLog,
) -> String {
    let legacy = row
        .public_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty() && !taken.contains(*id))
        .map(str::to_owned);
    let public_id = legacy.unwrap_or_else(|| {
        let generated = fresh_public_id(taken);
        issues.adjusted(WORKERS, row.id, format!("public_id baru {generated}"));
        generated
    });
    taken.insert(public_id.clone());
    public_id
}

fn fresh_public_id(taken: &HashSet<String>) -> String {
    loop {
        let candidate = domain::worker::generate_public_id();
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
}

fn photo_request(row: &LegacyWorker, issues: &mut IssueLog) -> Option<PhotoRequest> {
    let path = row
        .photo_path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())?;
    if REMOTE_PHOTO_PREFIXES
        .iter()
        .any(|prefix| path.starts_with(prefix))
    {
        issues.adjusted(
            WORKERS,
            row.id,
            "foto berupa tautan eksternal, tidak disalin",
        );
        return None;
    }
    Some(PhotoRequest {
        worker_id: row.id,
        legacy_path: path.to_owned(),
    })
}

fn worker_record(
    row: &LegacyWorker,
    public_id: String,
    context: &WorkerContext<'_>,
) -> WorkerRecord {
    WorkerRecord {
        id: row.id,
        public_id,
        agency_id: row.agency_id,
        category_id: row.category_id,
        location_id: known_location(row.location_id, context.location_ids),
        name: row.name.trim().to_owned(),
        gender: row
            .gender
            .as_deref()
            .map(str::to_lowercase)
            .filter(|gender| GENDERS.contains(&gender.as_str())),
        birth_date: row.birth_date,
        photo_path: None,
        bio: row.bio.clone(),
        experience_years: row.experience_years.max(0),
        is_available: row.is_available && row.availability_status == AVAILABLE_STATUS,
        is_active: row.is_active,
        verification_status: row.verification_status.clone(),
        verified_at: context.clock.instant(row.verified_at),
        rejection_reason: row.rejection_reason.clone(),
        rating: row.rating.clone(),
        total_reviews: row.total_reviews.max(0),
        total_completed_orders: row.total_completed_orders.max(0),
        min_price_idr: 0,
        stamps: context.clock.stamps(row.created_at, row.updated_at),
    }
}

pub fn worker_skills(
    rows: &[LegacyWorkerSkill],
    worker_ids: &HashSet<i64>,
    skill_ids: &HashSet<i64>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<WorkerSkillRecord> {
    let mut pairs = HashSet::new();
    rows.iter()
        .filter(|row| worker_ids.contains(&row.worker_id))
        .filter(|row| {
            let known = skill_ids.contains(&row.skill_id);
            if !known {
                issues.skipped(WORKER_SKILLS, row.worker_id, "skill tidak ditemukan");
            }
            known && pairs.insert((row.worker_id, row.skill_id))
        })
        .map(|row| WorkerSkillRecord {
            worker_id: row.worker_id,
            skill_id: row.skill_id,
            is_primary: row.is_primary,
            sort_order: row.sort_order,
            proficiency_level: proficiency(&row.proficiency_level),
            experience_years: row.experience_years.max(0),
            created_at: clock.or_now(row.created_at),
        })
        .collect()
}

fn proficiency(value: &str) -> String {
    let level = value.trim().to_lowercase();
    if PROFICIENCY_LEVELS.contains(&level.as_str()) {
        level
    } else {
        DEFAULT_PROFICIENCY.to_owned()
    }
}

pub fn pricings(
    rows: &[LegacyPricing],
    worker_ids: &HashSet<i64>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<PricingRecord> {
    rows.iter()
        .filter(|row| pricing_importable(row, worker_ids, issues))
        .map(|row| PricingRecord {
            id: row.id,
            worker_id: row.worker_id,
            pricing_type: row.pricing_type.clone(),
            price_idr: row.price_idr,
            min_order_amount_idr: row.min_order_amount.max(0),
            min_duration: row.min_duration.filter(|value| *value > 0),
            max_duration: row.max_duration.filter(|value| *value > 0),
            description: row.description.clone(),
            is_default: row.is_default,
            sort_order: row.sort_order,
            is_active: row.is_active,
            effective_date: row.effective_date,
            expiry_date: row.expiry_date,
            stamps: clock.stamps(row.created_at, row.updated_at),
        })
        .collect()
}

fn pricing_importable(
    row: &LegacyPricing,
    worker_ids: &HashSet<i64>,
    issues: &mut IssueLog,
) -> bool {
    if !worker_ids.contains(&row.worker_id) {
        return false;
    }
    let reason = if !PRICING_TYPES.contains(&row.pricing_type.as_str()) {
        Some(format!("tipe harga {} tidak didukung", row.pricing_type))
    } else if row.price_idr <= 0 {
        Some("harga harus lebih dari nol".to_owned())
    } else {
        None
    };
    if let Some(reason) = &reason {
        issues.skipped(PRICINGS, row.id, reason.clone());
    }
    reason.is_none()
}

pub fn min_prices(pricings: &[PricingRecord]) -> HashMap<i64, i64> {
    let mut minimum: HashMap<i64, i64> = HashMap::new();
    for pricing in pricings.iter().filter(|pricing| pricing.is_active) {
        minimum
            .entry(pricing.worker_id)
            .and_modify(|price| *price = (*price).min(pricing.price_idr))
            .or_insert(pricing.price_idr);
    }
    minimum
}

pub fn areas(
    rows: &[LegacyArea],
    worker_ids: &HashSet<i64>,
    location_ids: &HashSet<i64>,
    clock: &LegacyClock,
    issues: &mut IssueLog,
) -> Vec<AreaRecord> {
    let mut pairs = HashSet::new();
    rows.iter()
        .filter(|row| worker_ids.contains(&row.worker_id))
        .filter(|row| {
            let known = location_ids.contains(&row.location_id);
            if !known {
                issues.skipped(AREAS, row.id, "lokasi tidak ditemukan");
            }
            known && pairs.insert((row.worker_id, row.location_id))
        })
        .map(|row| AreaRecord {
            id: row.id,
            worker_id: row.worker_id,
            location_id: row.location_id,
            is_primary: row.is_primary,
            radius_km: row.radius_km.max(0),
            additional_fee_idr: row.additional_fee_idr.max(0),
            notes: row.notes.clone(),
            is_active: row.is_active,
            stamps: clock.stamps(row.created_at, row.updated_at),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn worker(id: i64, public_id: Option<&str>, photo: Option<&str>) -> LegacyWorker {
        LegacyWorker {
            id,
            public_id: public_id.map(str::to_owned),
            agency_id: 1,
            category_id: 1,
            location_id: Some(99),
            name: "Siti".to_owned(),
            gender: Some("Female".to_owned()),
            birth_date: None,
            photo_path: photo.map(str::to_owned),
            bio: None,
            experience_years: -1,
            is_available: true,
            availability_status: "busy".to_owned(),
            is_active: true,
            verification_status: "verified".to_owned(),
            verified_at: None,
            rejection_reason: None,
            rating: "4.50".to_owned(),
            total_reviews: 0,
            total_completed_orders: 0,
            created_at: None,
            updated_at: None,
            deleted_at: None,
        }
    }

    fn pricing(id: i64, pricing_type: &str, price_idr: i64) -> LegacyPricing {
        LegacyPricing {
            id,
            worker_id: 1,
            pricing_type: pricing_type.to_owned(),
            price_idr,
            min_duration: Some(0),
            max_duration: Some(3),
            description: None,
            is_active: true,
            is_default: false,
            sort_order: 0,
            min_order_amount: -5,
            effective_date: None,
            expiry_date: None,
            created_at: None,
            updated_at: None,
        }
    }

    #[test]
    fn maps_workers_with_photos_and_public_ids() {
        let clock = LegacyClock::new(Utc::now());
        let ids = HashSet::from([1]);
        let empty = HashSet::new();
        let context = WorkerContext {
            agency_ids: &ids,
            category_ids: &ids,
            location_ids: &empty,
            clock: &clock,
        };
        let mut issues = IssueLog::default();
        let rows = [
            worker(1, Some("WRK0001"), Some("workers/a.jpg")),
            worker(2, Some("WRK0001"), Some("https://contoh.id/a.jpg")),
            worker(3, None, None),
        ];
        let output = workers(&rows, &context, &mut issues);
        assert_eq!(output.workers.len(), 3);
        assert_eq!(output.workers[0].public_id, "WRK0001");
        assert_ne!(output.workers[1].public_id, "WRK0001");
        assert_eq!(output.workers[0].gender.as_deref(), Some("female"));
        assert_eq!(output.workers[0].location_id, None);
        assert_eq!(output.workers[0].experience_years, 0);
        assert!(!output.workers[0].is_available);
        assert_eq!(
            output.photos,
            vec![PhotoRequest {
                worker_id: 1,
                legacy_path: "workers/a.jpg".to_owned()
            }]
        );
    }

    #[test]
    fn skips_project_pricing_and_computes_minimum() {
        let clock = LegacyClock::new(Utc::now());
        let mut issues = IssueLog::default();
        let rows = [
            pricing(1, "monthly", 3_000_000),
            pricing(2, "project", 500_000),
            pricing(3, "daily", 150_000),
            pricing(4, "weekly", 0),
        ];
        let records = pricings(&rows, &HashSet::from([1]), &clock, &mut issues);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].min_duration, None);
        assert_eq!(records[0].min_order_amount_idr, 0);
        assert_eq!(min_prices(&records).get(&1), Some(&150_000));
        assert_eq!(issues.iter().count(), 2);
    }
}
