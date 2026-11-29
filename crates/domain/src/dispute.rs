use crate::ledger::SplitAmounts;
use crate::money::MoneyIdr;
use crate::pricing::{PricingError, platform_fee};
use crate::status::Resolution;
use crate::validation::{FieldErrors, char_count};

pub const COMPLAINT_MIN: usize = 20;
pub const COMPLAINT_MAX: usize = 2000;
pub const NOTE_MIN: usize = 5;
pub const NOTE_MAX: usize = 1000;
pub const TRANSFER_REF_MAX: usize = 150;
pub const MAX_EVIDENCE_FILES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Resolve(Resolution),
    Reject,
}

impl Decision {
    pub fn code(self) -> &'static str {
        match self {
            Decision::Resolve(Resolution::FullRefund) => "full_refund",
            Decision::Resolve(Resolution::FullRelease) => "full_release",
            Decision::Resolve(Resolution::Partial) => "partial",
            Decision::Reject => "reject",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "full_refund" => Some(Decision::Resolve(Resolution::FullRefund)),
            "full_release" => Some(Decision::Resolve(Resolution::FullRelease)),
            "partial" => Some(Decision::Resolve(Resolution::Partial)),
            "reject" => Some(Decision::Reject),
            _ => None,
        }
    }
}

pub fn resolution_label(code: &str) -> &'static str {
    match code {
        "full_refund" => "Refund penuh",
        "full_release" => "Dana diteruskan ke agency",
        "partial" => "Dibagi (refund sebagian)",
        _ => "-",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionDraft {
    pub decision: Decision,
    pub refund_amount: MoneyIdr,
    pub note: String,
}

pub fn validate_complaint(complaint: &str, evidence_count: usize) -> Result<String, FieldErrors> {
    let complaint = complaint.trim().to_owned();
    let mut errors = FieldErrors::new();
    if !(COMPLAINT_MIN..=COMPLAINT_MAX).contains(&char_count(&complaint)) {
        errors.add("complaint", "Keluhan 20 sampai 2000 karakter");
    }
    if evidence_count > MAX_EVIDENCE_FILES {
        errors.add("evidence", "Maksimal 5 file bukti");
    }
    errors.into_result(complaint)
}

pub fn validate_decision(
    decision: &str,
    refund_amount: &str,
    note: &str,
    total: MoneyIdr,
) -> Result<DecisionDraft, FieldErrors> {
    let mut errors = FieldErrors::new();
    let note = note.trim().to_owned();
    if !(NOTE_MIN..=NOTE_MAX).contains(&char_count(&note)) {
        errors.add("note", "Catatan keputusan 5 sampai 1000 karakter");
    }
    let Some(decision) = Decision::from_code(decision) else {
        errors.add("decision", "Pilih keputusan");
        return Err(errors);
    };
    let refund_amount = match decision {
        Decision::Resolve(Resolution::FullRefund) => total,
        Decision::Resolve(Resolution::Partial) => match MoneyIdr::parse(refund_amount) {
            Ok(amount) if !amount.is_zero() && amount < total => amount,
            _ => {
                errors.add(
                    "refund_amount",
                    format!("Nominal refund harus lebih dari 0 dan kurang dari {total}"),
                );
                MoneyIdr::ZERO
            }
        },
        Decision::Resolve(Resolution::FullRelease) | Decision::Reject => MoneyIdr::ZERO,
    };
    errors.into_result(DecisionDraft {
        decision,
        refund_amount,
        note,
    })
}

pub fn split_amounts(
    total: MoneyIdr,
    refund: MoneyIdr,
    fee_bps: i64,
) -> Result<SplitAmounts, PricingError> {
    let release = MoneyIdr::new(total.amount() - refund.amount())?;
    let fee = platform_fee(release, fee_bps)?;
    let agency = MoneyIdr::new(release.amount() - fee.amount())?;
    Ok(SplitAmounts {
        refund,
        fee,
        agency,
    })
}

pub fn validate_transfer(
    transfer_ref: &str,
    note: &str,
    has_proof: bool,
) -> Result<(String, Option<String>), FieldErrors> {
    let mut errors = FieldErrors::new();
    let transfer_ref = transfer_ref.trim().to_owned();
    if transfer_ref.is_empty() || char_count(&transfer_ref) > TRANSFER_REF_MAX {
        errors.add(
            "transfer_ref",
            "Nomor referensi transfer wajib diisi, maksimal 150 karakter",
        );
    }
    let note = note.trim().to_owned();
    if char_count(&note) > NOTE_MAX {
        errors.add("note", "Catatan maksimal 1000 karakter");
    }
    if !has_proof {
        errors.add("proof", "Bukti transfer wajib diunggah");
    }
    errors.into_result((transfer_ref, (!note.is_empty()).then_some(note)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn money(amount: i64) -> MoneyIdr {
        MoneyIdr::new(amount).unwrap_or_default()
    }

    #[test]
    fn complaint_requires_detail() {
        assert!(validate_complaint("Tidak datang", 0).is_err());
        assert!(
            validate_complaint("Tenaga kerja tidak datang dua hari berturut-turut", 6).is_err()
        );
        assert!(validate_complaint("Tenaga kerja tidak datang dua hari berturut-turut", 2).is_ok());
    }

    #[test]
    fn partial_refund_must_be_between_zero_and_total() {
        let total = money(1_000_000);
        assert!(validate_decision("partial", "0", "Dibagi rata", total).is_err());
        assert!(validate_decision("partial", "1.000.000", "Dibagi rata", total).is_err());
        let draft = validate_decision("partial", "400.000", "Dibagi rata", total);
        assert_eq!(draft.map(|d| d.refund_amount), Ok(money(400_000)));
    }

    #[test]
    fn full_refund_uses_total_and_reject_needs_note() {
        let total = money(1_000_000);
        assert_eq!(
            validate_decision("full_refund", "", "Pekerjaan tidak dilakukan", total)
                .map(|d| d.refund_amount),
            Ok(total)
        );
        assert!(validate_decision("reject", "", "", total).is_err());
        assert!(validate_decision("unknown", "", "Catatan cukup", total).is_err());
    }

    #[test]
    fn split_charges_fee_on_released_part_only() -> Result<(), PricingError> {
        let split = split_amounts(money(1_000_000), money(400_000), 500)?;
        assert_eq!(split.fee, money(30_000));
        assert_eq!(split.agency, money(570_000));
        assert_eq!(
            split.refund.amount() + split.fee.amount() + split.agency.amount(),
            1_000_000
        );
        Ok(())
    }

    #[test]
    fn transfer_requires_reference_and_proof() {
        assert!(validate_transfer("", "", true).is_err());
        assert!(validate_transfer("TRX-1", "", false).is_err());
        assert_eq!(
            validate_transfer(" TRX-1 ", "", true),
            Ok(("TRX-1".to_owned(), None))
        );
    }
}
