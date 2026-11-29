use crate::validation::{FieldErrors, char_count, is_valid_phone, normalize_phone};

pub const COMPANY_NAME_MIN: usize = 3;
pub const COMPANY_NAME_MAX: usize = 100;
pub const DESCRIPTION_MAX: usize = 2000;
pub const IDENTIFIER_MAX: usize = 50;
pub const ADDRESS_MAX: usize = 1000;

#[derive(Debug, Clone, Default)]
pub struct AgencyProfileInput {
    pub company_name: String,
    pub description: String,
    pub business_license_no: String,
    pub tax_id: String,
    pub phone: String,
    pub address: String,
    pub location_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgencyProfileDraft {
    pub company_name: String,
    pub description: Option<String>,
    pub business_license_no: Option<String>,
    pub tax_id: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub location_id: Option<i64>,
}

impl AgencyProfileInput {
    pub fn validate(&self, location_ids: &[i64]) -> Result<AgencyProfileDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let company_name = self.company_name.trim().to_owned();
        if !(COMPANY_NAME_MIN..=COMPANY_NAME_MAX).contains(&char_count(&company_name)) {
            errors.add("company_name", "Nama agency 3 sampai 100 karakter");
        }
        let description = bounded(
            &self.description,
            DESCRIPTION_MAX,
            "description",
            "Deskripsi maksimal 2000 karakter",
            &mut errors,
        );
        let business_license_no = bounded(
            &self.business_license_no,
            IDENTIFIER_MAX,
            "business_license_no",
            "Nomor izin usaha maksimal 50 karakter",
            &mut errors,
        );
        let tax_id = bounded(
            &self.tax_id,
            IDENTIFIER_MAX,
            "tax_id",
            "NPWP maksimal 50 karakter",
            &mut errors,
        );
        let address = bounded(
            &self.address,
            ADDRESS_MAX,
            "address",
            "Alamat maksimal 1000 karakter",
            &mut errors,
        );
        let phone = optional(&self.phone).map(|raw| normalize_phone(&raw));
        if phone.as_deref().is_some_and(|value| !is_valid_phone(value)) {
            errors.add("phone", "Nomor telepon harus 10 sampai 15 digit angka");
        }
        let location_id = match optional(&self.location_id) {
            None => None,
            Some(raw) => match raw.parse::<i64>() {
                Ok(id) if location_ids.contains(&id) => Some(id),
                _ => {
                    errors.add("location_id", "Pilih kota yang valid");
                    None
                }
            },
        };
        errors.into_result(AgencyProfileDraft {
            company_name,
            description,
            business_license_no,
            tax_id,
            phone,
            address,
            location_id,
        })
    }
}

fn optional(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn bounded(
    raw: &str,
    max: usize,
    field: &'static str,
    message: &str,
    errors: &mut FieldErrors,
) -> Option<String> {
    let value = optional(raw);
    if value.as_deref().map_or(0, char_count) > max {
        errors.add(field, message);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_minimal_profile() {
        let draft = AgencyProfileInput {
            company_name: "PT Amanah Jaya".into(),
            ..Default::default()
        }
        .validate(&[1]);
        assert_eq!(draft.map(|d| d.location_id), Ok(None));
    }

    #[test]
    fn rejects_unknown_location_and_bad_phone() {
        let errors = AgencyProfileInput {
            company_name: "PT".into(),
            phone: "12".into(),
            location_id: "9".into(),
            ..Default::default()
        }
        .validate(&[1])
        .err()
        .unwrap_or_default();
        for field in ["company_name", "phone", "location_id"] {
            assert!(errors.get(field).is_some(), "{field}");
        }
    }
}
