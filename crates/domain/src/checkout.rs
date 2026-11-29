use chrono::NaiveDate;

use crate::validation::{FieldErrors, char_count};
use crate::worker::PricingType;

pub const ADDRESS_MIN: usize = 10;
pub const ADDRESS_MAX: usize = 1000;
pub const SCOPE_MIN: usize = 10;
pub const SCOPE_MAX: usize = 2000;
pub const SCHEDULE_MAX: usize = 40;
pub const MAX_CONTRACT_DAYS: i64 = 366;
pub const REJECTION_MIN: usize = 5;
pub const REJECTION_MAX: usize = 500;

pub const STANDARD_TERMS: &str = "1. Pengunjung membayar total biaya kontrak melalui Pembantu.web.id dan dana ditahan sebagai escrow sampai pekerjaan selesai.\n2. Agency menjamin tenaga kerja hadir sesuai jadwal, lokasi, dan lingkup pekerjaan dalam kontrak ini.\n3. Setelah agency menandai pekerjaan selesai, pengunjung memiliki waktu untuk mengonfirmasi atau mengajukan dispute. Tanpa tanggapan, pekerjaan dianggap selesai secara otomatis.\n4. Dispute diputuskan oleh admin Pembantu.web.id dan dapat berupa pengembalian dana penuh, pelepasan dana penuh, atau pembagian dana.\n5. Biaya platform sudah termasuk dalam total biaya dan dikembalikan apabila dana dikembalikan penuh kepada pengunjung.";

#[derive(Debug, Clone, Default)]
pub struct CheckoutInput {
    pub scheme: String,
    pub start_date: String,
    pub end_date: String,
    pub location_id: String,
    pub work_address: String,
    pub scope_of_work: String,
    pub work_days: String,
    pub work_hours: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutDraft {
    pub scheme: PricingType,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub location_id: i64,
    pub work_address: String,
    pub scope_of_work: String,
    pub work_days: Option<String>,
    pub work_hours: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct CheckoutOptions<'a> {
    pub today: NaiveDate,
    pub schemes: &'a [PricingType],
    pub area_location_ids: &'a [i64],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckoutStep {
    Schedule,
    Location,
}

impl CheckoutInput {
    pub fn validate_step(
        &self,
        step: CheckoutStep,
        options: CheckoutOptions<'_>,
    ) -> Result<(), FieldErrors> {
        let mut errors = FieldErrors::new();
        match step {
            CheckoutStep::Schedule => {
                self.check_schedule(options, &mut errors);
            }
            CheckoutStep::Location => {
                self.check_location(options, &mut errors);
            }
        }
        errors.into_result(())
    }

    pub fn validate(&self, options: CheckoutOptions<'_>) -> Result<CheckoutDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let schedule = self.check_schedule(options, &mut errors);
        let location = self.check_location(options, &mut errors);
        match (schedule, location) {
            (Some((scheme, start_date, end_date)), Some(location_id)) => {
                errors.into_result(CheckoutDraft {
                    scheme,
                    start_date,
                    end_date,
                    location_id,
                    work_address: self.work_address.trim().to_owned(),
                    scope_of_work: self.scope_of_work.trim().to_owned(),
                    work_days: optional(&self.work_days),
                    work_hours: optional(&self.work_hours),
                })
            }
            _ => Err(errors),
        }
    }

    fn check_schedule(
        &self,
        options: CheckoutOptions<'_>,
        errors: &mut FieldErrors,
    ) -> Option<(PricingType, NaiveDate, NaiveDate)> {
        let scheme = match self.scheme.parse::<PricingType>() {
            Ok(scheme) if options.schemes.contains(&scheme) => Some(scheme),
            _ => {
                errors.add("scheme", "Pilih skema harga yang tersedia");
                None
            }
        };
        let start = self.start_date.trim().parse::<NaiveDate>().ok();
        let end = self.end_date.trim().parse::<NaiveDate>().ok();
        match start {
            None => errors.add("start_date", "Tanggal mulai wajib diisi"),
            Some(date) if date < options.today => {
                errors.add("start_date", "Tanggal mulai tidak boleh sebelum hari ini")
            }
            Some(_) => {}
        }
        match (start, end) {
            (_, None) => errors.add("end_date", "Tanggal selesai wajib diisi"),
            (Some(start), Some(end)) if end < start => {
                errors.add(
                    "end_date",
                    "Tanggal selesai tidak boleh sebelum tanggal mulai",
                );
            }
            (Some(start), Some(end)) if (end - start).num_days() >= MAX_CONTRACT_DAYS => {
                errors.add("end_date", "Durasi kontrak maksimal 1 tahun");
            }
            _ => {}
        }
        if self.work_days.trim().chars().count() > SCHEDULE_MAX {
            errors.add("work_days", "Hari kerja maksimal 40 karakter");
        }
        if self.work_hours.trim().chars().count() > SCHEDULE_MAX {
            errors.add("work_hours", "Jam kerja maksimal 40 karakter");
        }
        Some((scheme?, start?, end?))
    }

    fn check_location(
        &self,
        options: CheckoutOptions<'_>,
        errors: &mut FieldErrors,
    ) -> Option<i64> {
        let location = match self.location_id.trim().parse::<i64>() {
            Ok(id) if options.area_location_ids.contains(&id) => Some(id),
            Ok(_) => {
                errors.add(
                    "location_id",
                    "Lokasi ini di luar area layanan tenaga kerja",
                );
                None
            }
            Err(_) => {
                errors.add("location_id", "Pilih lokasi kerja");
                None
            }
        };
        let address_length = char_count(self.work_address.trim());
        if !(ADDRESS_MIN..=ADDRESS_MAX).contains(&address_length) {
            errors.add("work_address", "Alamat lengkap 10 sampai 1000 karakter");
        }
        let scope_length = char_count(self.scope_of_work.trim());
        if !(SCOPE_MIN..=SCOPE_MAX).contains(&scope_length) {
            errors.add("scope_of_work", "Lingkup pekerjaan 10 sampai 2000 karakter");
        }
        location
    }
}

pub fn validate_rejection_reason(reason: &str) -> Result<String, FieldErrors> {
    let reason = reason.trim().to_owned();
    let mut errors = FieldErrors::new();
    if !(REJECTION_MIN..=REJECTION_MAX).contains(&char_count(&reason)) {
        errors.add("reason", "Alasan penolakan 5 sampai 500 karakter");
    }
    errors.into_result(reason)
}

fn optional(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMES: [PricingType; 2] = [PricingType::Monthly, PricingType::Daily];
    const AREAS: [i64; 2] = [10, 11];

    fn options() -> CheckoutOptions<'static> {
        CheckoutOptions {
            today: NaiveDate::from_ymd_opt(2026, 11, 29).unwrap_or_default(),
            schemes: &SCHEMES,
            area_location_ids: &AREAS,
        }
    }

    fn valid() -> CheckoutInput {
        CheckoutInput {
            scheme: "monthly".into(),
            start_date: "2026-12-01".into(),
            end_date: "2027-01-31".into(),
            location_id: "10".into(),
            work_address: "Jl. Mawar No. 1, Depok".into(),
            scope_of_work: "Membersihkan rumah dan memasak".into(),
            work_days: "Senin - Sabtu".into(),
            work_hours: String::new(),
        }
    }

    #[test]
    fn accepts_valid_checkout() {
        let draft = valid().validate(options());
        assert_eq!(draft.as_ref().map(|d| d.scheme), Ok(PricingType::Monthly));
        assert_eq!(draft.map(|d| d.work_hours), Ok(None));
    }

    #[test]
    fn rejects_unavailable_scheme_and_past_start() {
        let input = CheckoutInput {
            scheme: "weekly".into(),
            start_date: "2026-11-01".into(),
            ..valid()
        };
        let errors = input
            .validate_step(CheckoutStep::Schedule, options())
            .err()
            .unwrap_or_default();
        assert!(errors.get("scheme").is_some());
        assert!(errors.get("start_date").is_some());
    }

    #[test]
    fn rejects_location_outside_service_area() {
        let input = CheckoutInput {
            location_id: "99".into(),
            ..valid()
        };
        let errors = input.validate(options()).err().unwrap_or_default();
        assert_eq!(
            errors.get("location_id"),
            Some("Lokasi ini di luar area layanan tenaga kerja")
        );
    }

    #[test]
    fn rejects_contract_longer_than_a_year() {
        let input = CheckoutInput {
            end_date: "2027-12-31".into(),
            ..valid()
        };
        let errors = input.validate(options()).err().unwrap_or_default();
        assert!(errors.get("end_date").is_some());
    }

    #[test]
    fn rejection_reason_length() {
        assert!(validate_rejection_reason("no").is_err());
        assert_eq!(
            validate_rejection_reason("  Jadwal penuh ").ok().as_deref(),
            Some("Jadwal penuh")
        );
    }
}
