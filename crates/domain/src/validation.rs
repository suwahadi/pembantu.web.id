use std::collections::BTreeMap;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FieldErrors(BTreeMap<&'static str, String>);

impl FieldErrors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, field: &'static str, message: impl Into<String>) {
        self.0.entry(field).or_insert_with(|| message.into());
    }

    pub fn get(&self, field: &str) -> Option<&str> {
        self.0.get(field).map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn into_result<T>(self, value: T) -> Result<T, FieldErrors> {
        if self.is_empty() {
            Ok(value)
        } else {
            Err(self)
        }
    }
}

pub fn char_count(value: &str) -> usize {
    value.chars().count()
}

pub fn is_valid_email(value: &str) -> bool {
    let Some((local, domain)) = value.split_once('@') else {
        return false;
    };
    let domain_has_dot = domain.split('.').filter(|label| !label.is_empty()).count() >= 2;
    !local.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain_has_dot
        && !value.chars().any(char::is_whitespace)
        && value.matches('@').count() == 1
}

pub fn normalize_phone(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '(' | ')' | '.'))
        .collect()
}

pub fn is_valid_phone(normalized: &str) -> bool {
    let digits = normalized.strip_prefix('+').unwrap_or(normalized);
    (10..=15).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_first_error_per_field() {
        let mut errors = FieldErrors::new();
        errors.add("email", "pertama");
        errors.add("email", "kedua");
        assert_eq!(errors.get("email"), Some("pertama"));
    }

    #[test]
    fn validates_email_shape() {
        assert!(is_valid_email("budi@contoh.id"));
        assert!(!is_valid_email("budi@contoh"));
        assert!(!is_valid_email("budi contoh@a.id"));
        assert!(!is_valid_email("@contoh.id"));
        assert!(!is_valid_email("a@@contoh.id"));
    }

    #[test]
    fn validates_phone_after_normalizing() {
        assert!(is_valid_phone(&normalize_phone("0812-3456-7890")));
        assert!(is_valid_phone(&normalize_phone("+62 812 3456 7890")));
        assert!(!is_valid_phone(&normalize_phone("12345")));
        assert!(!is_valid_phone(&normalize_phone("08123abc7890")));
    }
}
