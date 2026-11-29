pub const FIRST_NAME_MAX: usize = 20;
pub const EMAIL_MAX: usize = 45;
pub const PHONE_MAX: usize = 19;
pub const ITEM_NAME_MAX: usize = 50;

pub fn truncate(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

pub fn phone(value: &str) -> String {
    let filtered: String = value
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    truncate(&filtered, PHONE_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_by_characters() {
        assert_eq!(
            truncate("  Budi Santoso Wirawan Pratama  ", FIRST_NAME_MAX),
            "Budi Santoso Wirawan"
        );
    }

    #[test]
    fn keeps_only_phone_characters() {
        assert_eq!(phone("+62 812-3456-7890"), "+6281234567890");
    }
}
