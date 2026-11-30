use sha2::{Digest, Sha256};

const TOKEN_BYTES: usize = 32;
const TOKEN_HEX_LEN: usize = TOKEN_BYTES * 2;
const RESET_TTL_MINUTES: i64 = 60;
const VERIFICATION_TTL_MINUTES: i64 = 48 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenPurpose {
    PasswordReset,
    EmailVerification,
}

impl TokenPurpose {
    pub fn code(self) -> &'static str {
        match self {
            TokenPurpose::PasswordReset => "password_reset",
            TokenPurpose::EmailVerification => "email_verification",
        }
    }

    pub fn ttl_minutes(self) -> i64 {
        match self {
            TokenPurpose::PasswordReset => RESET_TTL_MINUTES,
            TokenPurpose::EmailVerification => VERIFICATION_TTL_MINUTES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedToken {
    pub raw: String,
    pub hash: String,
}

pub fn issue() -> IssuedToken {
    let bytes: [u8; TOKEN_BYTES] = rand::random();
    let raw = to_hex(&bytes);
    IssuedToken {
        hash: hash(&raw),
        raw,
    }
}

pub fn hash(raw: &str) -> String {
    to_hex(&Sha256::digest(raw.as_bytes()))
}

pub fn is_well_formed(raw: &str) -> bool {
    raw.len() == TOKEN_HEX_LEN && raw.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issued_tokens_are_random_and_hashed() {
        let first = issue();
        let second = issue();
        assert_ne!(first.raw, second.raw);
        assert!(is_well_formed(&first.raw));
        assert_eq!(first.hash, hash(&first.raw));
        assert_ne!(first.hash, first.raw);
        assert!(!is_well_formed("../../etc/passwd"));
        assert!(!is_well_formed(&first.raw[1..]));
    }
}
