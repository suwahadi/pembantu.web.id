use std::fmt;

use aes_gcm::aead::{Aead, Generate, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

const VERSION_PREFIX: &str = "v1:";
const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 12;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CipherError {
    #[error("SETTINGS_ENCRYPTION_KEY harus berupa base64 dari 32 byte")]
    InvalidKey,
    #[error("gagal mengenkripsi nilai rahasia")]
    Encrypt,
    #[error("nilai rahasia tidak bisa dibuka, periksa SETTINGS_ENCRYPTION_KEY")]
    Decrypt,
}

#[derive(Clone)]
pub struct SecretCipher {
    cipher: Aes256Gcm,
}

impl fmt::Debug for SecretCipher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretCipher")
    }
}

impl SecretCipher {
    pub fn from_base64(encoded: &str) -> Result<Self, CipherError> {
        let bytes = STANDARD
            .decode(encoded.trim())
            .map_err(|_| CipherError::InvalidKey)?;
        if bytes.len() != KEY_BYTES {
            return Err(CipherError::InvalidKey);
        }
        let cipher = Aes256Gcm::new_from_slice(&bytes).map_err(|_| CipherError::InvalidKey)?;
        Ok(Self { cipher })
    }

    pub fn encrypt(&self, context: &str, plain: &str) -> Result<String, CipherError> {
        let nonce = Nonce::generate();
        let sealed = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plain.as_bytes(),
                    aad: context.as_bytes(),
                },
            )
            .map_err(|_| CipherError::Encrypt)?;
        let mut packed = nonce.to_vec();
        packed.extend_from_slice(&sealed);
        Ok(format!("{VERSION_PREFIX}{}", STANDARD.encode(packed)))
    }

    pub fn decrypt(&self, context: &str, stored: &str) -> Result<String, CipherError> {
        let encoded = stored
            .strip_prefix(VERSION_PREFIX)
            .ok_or(CipherError::Decrypt)?;
        let packed = STANDARD.decode(encoded).map_err(|_| CipherError::Decrypt)?;
        if packed.len() <= NONCE_BYTES {
            return Err(CipherError::Decrypt);
        }
        let (nonce_bytes, sealed) = packed.split_at(NONCE_BYTES);
        let nonce = Nonce::try_from(nonce_bytes).map_err(|_| CipherError::Decrypt)?;
        let plain = self
            .cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: sealed,
                    aad: context.as_bytes(),
                },
            )
            .map_err(|_| CipherError::Decrypt)?;
        String::from_utf8(plain).map_err(|_| CipherError::Decrypt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_KEY: &str = "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=";

    #[test]
    fn round_trips_and_binds_context() -> Result<(), CipherError> {
        let cipher = SecretCipher::from_base64(TEST_KEY)?;
        let sealed = cipher.encrypt("email.api_key", "xkeysib-123")?;
        assert!(sealed.starts_with(VERSION_PREFIX));
        assert!(!sealed.contains("xkeysib"));
        assert_eq!(cipher.decrypt("email.api_key", &sealed)?, "xkeysib-123");
        assert_eq!(
            cipher.decrypt("payment.server_key", &sealed),
            Err(CipherError::Decrypt)
        );
        assert_ne!(cipher.encrypt("email.api_key", "xkeysib-123")?, sealed);
        Ok(())
    }

    #[test]
    fn rejects_bad_keys_and_tampering() -> Result<(), CipherError> {
        assert_eq!(
            SecretCipher::from_base64("pendek").err(),
            Some(CipherError::InvalidKey)
        );
        let cipher = SecretCipher::from_base64(TEST_KEY)?;
        assert_eq!(cipher.decrypt("k", "v1:AAAA"), Err(CipherError::Decrypt));
        assert_eq!(
            cipher.decrypt("k", "tanpa-prefix"),
            Err(CipherError::Decrypt)
        );
        Ok(())
    }
}
