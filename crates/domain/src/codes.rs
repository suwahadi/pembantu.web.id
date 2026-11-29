use chrono::NaiveDate;

pub const ORDER_PREFIX: &str = "PBT";
pub const CONTRACT_PREFIX: &str = "CTR";
const SUFFIX_LENGTH: usize = 6;
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

pub fn generate(prefix: &str, date: NaiveDate) -> String {
    let suffix: String = (0..SUFFIX_LENGTH)
        .map(|_| {
            let index = rand::random_range(0..ALPHABET.len());
            ALPHABET.get(index).copied().map_or('A', char::from)
        })
        .collect();
    format!("{prefix}-{}-{suffix}", date.format("%y%m%d"))
}

pub fn midtrans_order_id(order_code: &str, attempt_no: i32) -> String {
    format!("{order_code}-{attempt_no}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_has_prefix_date_and_suffix() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 29).unwrap_or_default();
        let code = generate(ORDER_PREFIX, date);
        assert!(code.starts_with("PBT-261129-"));
        assert_eq!(code.len(), "PBT-261129-".len() + SUFFIX_LENGTH);
        assert!(code.bytes().skip(11).all(|b| ALPHABET.contains(&b)));
    }

    #[test]
    fn midtrans_id_appends_attempt() {
        assert_eq!(
            midtrans_order_id("PBT-261129-ABCDEF", 2),
            "PBT-261129-ABCDEF-2"
        );
    }
}
