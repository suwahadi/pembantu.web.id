use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MoneyIdr(i64);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum MoneyError {
    #[error("nominal tidak boleh negatif")]
    Negative,
    #[error("nominal terlalu besar")]
    Overflow,
    #[error("format nominal tidak valid")]
    Invalid,
}

impl MoneyIdr {
    pub const ZERO: MoneyIdr = MoneyIdr(0);

    pub fn new(amount: i64) -> Result<Self, MoneyError> {
        if amount < 0 {
            return Err(MoneyError::Negative);
        }
        Ok(Self(amount))
    }

    pub fn amount(self) -> i64 {
        self.0
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn checked_add(self, other: MoneyIdr) -> Result<Self, MoneyError> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or(MoneyError::Overflow)
    }

    pub fn checked_mul(self, factor: u32) -> Result<Self, MoneyError> {
        self.0
            .checked_mul(i64::from(factor))
            .map(Self)
            .ok_or(MoneyError::Overflow)
    }

    pub fn parse(input: &str) -> Result<Self, MoneyError> {
        let digits: String = input
            .trim()
            .trim_start_matches("Rp")
            .chars()
            .filter(|c| !matches!(c, '.' | ' ' | '\u{a0}'))
            .collect();
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return Err(MoneyError::Invalid);
        }
        digits
            .parse::<i64>()
            .map(Self)
            .map_err(|_| MoneyError::Overflow)
    }

    pub fn plain(self) -> String {
        group_thousands(self.0)
    }
}

impl fmt::Display for MoneyIdr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rp {}", group_thousands(self.0))
    }
}

fn group_thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    if value < 0 {
        format!("-{grouped}")
    } else {
        grouped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rupiah_with_dot_separator() {
        assert_eq!(MoneyIdr(0).to_string(), "Rp 0");
        assert_eq!(MoneyIdr(950).to_string(), "Rp 950");
        assert_eq!(MoneyIdr(1_000).to_string(), "Rp 1.000");
        assert_eq!(MoneyIdr(3_500_000).to_string(), "Rp 3.500.000");
    }

    #[test]
    fn parses_user_input() {
        assert_eq!(MoneyIdr::parse("1.500.000"), Ok(MoneyIdr(1_500_000)));
        assert_eq!(MoneyIdr::parse("Rp 250.000"), Ok(MoneyIdr(250_000)));
        assert_eq!(MoneyIdr::parse("abc"), Err(MoneyError::Invalid));
        assert_eq!(MoneyIdr::parse("-5"), Err(MoneyError::Invalid));
        assert_eq!(MoneyIdr::parse(""), Err(MoneyError::Invalid));
    }

    #[test]
    fn rejects_negative_and_overflow() {
        assert_eq!(MoneyIdr::new(-1), Err(MoneyError::Negative));
        assert_eq!(
            MoneyIdr(i64::MAX).checked_add(MoneyIdr(1)),
            Err(MoneyError::Overflow)
        );
        assert_eq!(MoneyIdr(100).checked_mul(3), Ok(MoneyIdr(300)));
    }
}
