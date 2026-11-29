use domain::money::MoneyIdr;
use domain::status::PaymentStatus;
use serde::Deserialize;
use sha2::{Digest, Sha512};
use subtle::ConstantTimeEq;

const FRAUD_ACCEPT: &str = "accept";
const FRAUD_CHALLENGE: &str = "challenge";

#[derive(Debug, Clone, Deserialize)]
pub struct Notification {
    pub order_id: String,
    pub status_code: String,
    pub gross_amount: String,
    pub signature_key: String,
    pub transaction_status: String,
    #[serde(default)]
    pub fraud_status: Option<String>,
    #[serde(default)]
    pub transaction_id: Option<String>,
    #[serde(default)]
    pub payment_type: Option<String>,
}

impl Notification {
    pub fn is_signature_valid(&self, secret: &str) -> bool {
        let expected = signature(
            &self.order_id,
            &self.status_code,
            &self.gross_amount,
            secret,
        );
        expected
            .as_bytes()
            .ct_eq(self.signature_key.to_ascii_lowercase().as_bytes())
            .into()
    }

    pub fn amount(&self) -> Option<MoneyIdr> {
        parse_amount(&self.gross_amount)
    }

    pub fn outcome(&self) -> Option<PaymentStatus> {
        outcome(&self.transaction_status, self.fraud_status.as_deref())
    }
}

pub fn signature(order_id: &str, status_code: &str, gross_amount: &str, secret: &str) -> String {
    let digest =
        Sha512::digest(format!("{order_id}{status_code}{gross_amount}{secret}").as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn parse_amount(raw: &str) -> Option<MoneyIdr> {
    let (whole, fraction) = raw.trim().split_once('.').unwrap_or((raw.trim(), "0"));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !fraction.chars().all(|c| c == '0')
    {
        return None;
    }
    whole
        .parse::<i64>()
        .ok()
        .and_then(|value| MoneyIdr::new(value).ok())
}

pub fn outcome(transaction_status: &str, fraud_status: Option<&str>) -> Option<PaymentStatus> {
    match transaction_status {
        "capture" => match fraud_status {
            None | Some(FRAUD_ACCEPT) => Some(PaymentStatus::Settlement),
            Some(FRAUD_CHALLENGE) => Some(PaymentStatus::Pending),
            Some(_) => Some(PaymentStatus::Deny),
        },
        "settlement" => Some(PaymentStatus::Settlement),
        "pending" | "authorize" => Some(PaymentStatus::Pending),
        "deny" | "failure" => Some(PaymentStatus::Deny),
        "cancel" => Some(PaymentStatus::Cancel),
        "expire" => Some(PaymentStatus::Expire),
        "refund" | "partial_refund" => Some(PaymentStatus::Refund),
        "chargeback" | "partial_chargeback" => Some(PaymentStatus::Chargeback),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification(secret: &str) -> Notification {
        Notification {
            order_id: "PBT-261129-ABCDEF-1".into(),
            status_code: "200".into(),
            gross_amount: "3500000.00".into(),
            signature_key: signature("PBT-261129-ABCDEF-1", "200", "3500000.00", secret),
            transaction_status: "settlement".into(),
            fraud_status: Some("accept".into()),
            transaction_id: Some("tx-1".into()),
            payment_type: Some("bank_transfer".into()),
        }
    }

    #[test]
    fn verifies_with_signature_secret_key() {
        let notification = notification("signature-secret");
        assert!(notification.is_signature_valid("signature-secret"));
        assert!(!notification.is_signature_valid("server-key"));
    }

    #[test]
    fn signature_is_sha512_hex() {
        let value = signature("a", "200", "1.00", "k");
        assert_eq!(value.len(), 128);
        assert!(value.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn tampered_amount_fails_verification() {
        let mut notification = notification("secret");
        notification.gross_amount = "1.00".into();
        assert!(!notification.is_signature_valid("secret"));
    }

    #[test]
    fn parses_midtrans_amounts() {
        assert_eq!(
            parse_amount("3500000.00").map(MoneyIdr::amount),
            Some(3_500_000)
        );
        assert_eq!(parse_amount("150000").map(MoneyIdr::amount), Some(150_000));
        assert_eq!(parse_amount("10.50"), None);
        assert_eq!(parse_amount("-1.00"), None);
    }

    #[test]
    fn maps_transaction_status() {
        assert_eq!(
            outcome("capture", Some("accept")),
            Some(PaymentStatus::Settlement)
        );
        assert_eq!(
            outcome("capture", Some("challenge")),
            Some(PaymentStatus::Pending)
        );
        assert_eq!(outcome("expire", None), Some(PaymentStatus::Expire));
        assert_eq!(outcome("partial_refund", None), Some(PaymentStatus::Refund));
        assert_eq!(outcome("unknown", None), None);
    }
}
