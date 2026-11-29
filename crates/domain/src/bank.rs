use crate::validation::{FieldErrors, char_count};

pub const ACCOUNT_NO_MIN: usize = 8;
pub const ACCOUNT_NO_MAX: usize = 30;
pub const ACCOUNT_NAME_MIN: usize = 3;
pub const ACCOUNT_NAME_MAX: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bank {
    pub code: &'static str,
    pub name: &'static str,
}

pub const BANKS: [Bank; 14] = [
    Bank {
        code: "bca",
        name: "BCA",
    },
    Bank {
        code: "bni",
        name: "BNI",
    },
    Bank {
        code: "bri",
        name: "BRI",
    },
    Bank {
        code: "mandiri",
        name: "Bank Mandiri",
    },
    Bank {
        code: "bsi",
        name: "Bank Syariah Indonesia",
    },
    Bank {
        code: "btn",
        name: "BTN",
    },
    Bank {
        code: "cimb",
        name: "CIMB Niaga",
    },
    Bank {
        code: "danamon",
        name: "Bank Danamon",
    },
    Bank {
        code: "permata",
        name: "PermataBank",
    },
    Bank {
        code: "ocbc",
        name: "OCBC",
    },
    Bank {
        code: "panin",
        name: "Panin Bank",
    },
    Bank {
        code: "maybank",
        name: "Maybank Indonesia",
    },
    Bank {
        code: "jago",
        name: "Bank Jago",
    },
    Bank {
        code: "seabank",
        name: "SeaBank",
    },
];

#[derive(Debug, Clone, Default)]
pub struct BankAccountInput {
    pub bank_code: String,
    pub account_no: String,
    pub account_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankAccountDraft {
    pub bank_code: &'static str,
    pub bank_name: &'static str,
    pub account_no: String,
    pub account_name: String,
}

pub fn find_bank(code: &str) -> Option<Bank> {
    BANKS.into_iter().find(|bank| bank.code == code)
}

impl BankAccountInput {
    pub fn validate(&self) -> Result<BankAccountDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let bank = find_bank(self.bank_code.trim());
        if bank.is_none() {
            errors.add("bank_code", "Pilih bank");
        }
        let account_no: String = self
            .account_no
            .chars()
            .filter(|c| !matches!(c, ' ' | '-' | '.'))
            .collect();
        let digits_ok = account_no.chars().all(|c| c.is_ascii_digit());
        if !digits_ok || !(ACCOUNT_NO_MIN..=ACCOUNT_NO_MAX).contains(&account_no.len()) {
            errors.add("account_no", "Nomor rekening harus 8 sampai 30 digit angka");
        }
        let account_name = self.account_name.trim().to_owned();
        if !(ACCOUNT_NAME_MIN..=ACCOUNT_NAME_MAX).contains(&char_count(&account_name)) {
            errors.add(
                "account_name",
                "Nama pemilik rekening 3 sampai 120 karakter",
            );
        }
        match bank {
            Some(bank) => errors.into_result(BankAccountDraft {
                bank_code: bank.code,
                bank_name: bank.name,
                account_no,
                account_name,
            }),
            None => Err(errors),
        }
    }
}

pub fn mask_account_no(account_no: &str) -> String {
    let visible: String = account_no
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let hidden = account_no
        .chars()
        .count()
        .saturating_sub(visible.chars().count());
    format!("{}{visible}", "•".repeat(hidden))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_valid_account() {
        let draft = BankAccountInput {
            bank_code: "bca".into(),
            account_no: "1234-5678-90".into(),
            account_name: " Budi Santoso ".into(),
        }
        .validate();
        assert_eq!(
            draft,
            Ok(BankAccountDraft {
                bank_code: "bca",
                bank_name: "BCA",
                account_no: "1234567890".into(),
                account_name: "Budi Santoso".into(),
            })
        );
    }

    #[test]
    fn rejects_unknown_bank_and_short_number() {
        let errors = BankAccountInput {
            bank_code: "xyz".into(),
            account_no: "12ab".into(),
            account_name: "Bu".into(),
        }
        .validate()
        .err()
        .unwrap_or_default();
        for field in ["bank_code", "account_no", "account_name"] {
            assert!(errors.get(field).is_some(), "{field}");
        }
    }

    #[test]
    fn masks_all_but_last_four_digits() {
        assert_eq!(mask_account_no("1234567890"), "••••••7890");
        assert_eq!(mask_account_no("123"), "123");
    }
}
