use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Argon2, PasswordHash};

const BCRYPT_PREFIXES: [&str; 3] = ["$2y$", "$2b$", "$2a$"];

#[derive(Debug, thiserror::Error)]
#[error("gagal membuat hash password")]
pub struct HashError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verification {
    Valid { needs_rehash: bool },
    Invalid,
}

pub fn hash(plain: &str) -> Result<String, HashError> {
    Argon2::default()
        .hash_password(plain.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|_| HashError)
}

pub fn verify(plain: &str, stored: &str) -> Verification {
    if is_legacy_bcrypt(stored) {
        return verify_bcrypt(plain, stored);
    }
    verify_argon2(plain, stored)
}

pub fn is_supported_hash(stored: &str) -> bool {
    is_legacy_bcrypt(stored) || PasswordHash::new(stored).is_ok()
}

fn is_legacy_bcrypt(stored: &str) -> bool {
    BCRYPT_PREFIXES
        .iter()
        .any(|prefix| stored.starts_with(prefix))
}

fn verify_bcrypt(plain: &str, stored: &str) -> Verification {
    match bcrypt::verify(plain, stored) {
        Ok(true) => Verification::Valid { needs_rehash: true },
        _ => Verification::Invalid,
    }
}

fn verify_argon2(plain: &str, stored: &str) -> Verification {
    let Ok(parsed) = stored.parse::<PasswordHash>() else {
        return Verification::Invalid;
    };
    match Argon2::default().verify_password(plain.as_bytes(), &parsed) {
        Ok(()) => Verification::Valid {
            needs_rehash: false,
        },
        Err(_) => Verification::Invalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2_round_trip() -> Result<(), HashError> {
        let stored = hash("rahasia-123")?;
        assert!(stored.starts_with("$argon2id$"));
        assert_eq!(
            verify("rahasia-123", &stored),
            Verification::Valid {
                needs_rehash: false
            }
        );
        assert_eq!(verify("salah", &stored), Verification::Invalid);
        Ok(())
    }

    #[test]
    fn laravel_bcrypt_hash_is_accepted_and_flagged_for_rehash() -> Result<(), bcrypt::BcryptError> {
        let legacy = bcrypt::hash("password", 4)?.replacen("$2b$", "$2y$", 1);
        assert_eq!(
            verify("password", &legacy),
            Verification::Valid { needs_rehash: true }
        );
        assert_eq!(verify("bukan", &legacy), Verification::Invalid);
        Ok(())
    }

    #[test]
    fn garbage_hash_is_invalid() {
        assert_eq!(verify("apa saja", "bukan-hash"), Verification::Invalid);
    }
}
