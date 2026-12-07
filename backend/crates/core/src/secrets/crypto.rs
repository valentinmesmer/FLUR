// SPDX-License-Identifier: MIT

//! Encryption of tenant secrets (rule S1): XChaCha20-Poly1305 with the
//! `SECRETS_KEY`, a random 24-byte nonce per write and the associated data
//! `tenant_id || binding` (instance and name), so a ciphertext cannot be moved to another
//! tenant, instance or name.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use flur_module_api::TenantId;

/// Length of the nonce in bytes.
pub const NONCE_LEN: usize = 24;

/// The 32-byte key encrypting tenant secrets. Never printed.
#[derive(Clone)]
pub struct SecretsKey([u8; 32]);

/// `SECRETS_KEY` is not 32 bytes of standard base64.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("SECRETS_KEY must be 32 bytes, base64 encoded")]
pub struct InvalidKey;

/// A ciphertext could not be decrypted (wrong key, tenant, name or tampering).
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("secret could not be decrypted")]
pub struct DecryptError;

impl SecretsKey {
    /// Parses the base64 representation.
    ///
    /// # Errors
    /// [`InvalidKey`] unless it decodes to exactly 32 bytes.
    pub fn from_base64(encoded: &str) -> Result<Self, InvalidKey> {
        let bytes = STANDARD.decode(encoded.trim()).map_err(|_| InvalidKey)?;
        let key: [u8; 32] = bytes.try_into().map_err(|_| InvalidKey)?;
        Ok(Self(key))
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new((&self.0).into())
    }

    /// Encrypts `plaintext` for `(tenant_id, name)` with a fresh random nonce.
    ///
    /// # Panics
    /// Never in practice: encryption of in-memory buffers cannot fail.
    #[must_use]
    pub fn encrypt(
        &self,
        tenant_id: TenantId,
        name: &str,
        plaintext: &str,
    ) -> ([u8; NONCE_LEN], Vec<u8>) {
        let mut nonce = [0_u8; NONCE_LEN];
        rand::fill(&mut nonce);
        let aad = associated_data(tenant_id, name);
        let ciphertext = self
            .cipher()
            .encrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: &aad,
                },
            )
            .expect("in-memory AEAD encryption cannot fail");
        (nonce, ciphertext)
    }

    /// Decrypts a stored secret.
    ///
    /// # Errors
    /// [`DecryptError`] for a wrong key, tenant, name, nonce or a modified ciphertext.
    pub fn decrypt(
        &self,
        tenant_id: TenantId,
        name: &str,
        nonce: &[u8],
        ciphertext: &[u8],
    ) -> Result<String, DecryptError> {
        let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| DecryptError)?;
        let aad = associated_data(tenant_id, name);
        let plain = self
            .cipher()
            .decrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| DecryptError)?;
        String::from_utf8(plain).map_err(|_| DecryptError)
    }
}

fn associated_data(tenant_id: TenantId, name: &str) -> Vec<u8> {
    let mut aad = tenant_id.as_uuid().as_bytes().to_vec();
    aad.extend_from_slice(name.as_bytes());
    aad
}

impl fmt::Debug for SecretsKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretsKey(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> SecretsKey {
        SecretsKey::from_base64(&STANDARD.encode([byte; 32])).unwrap()
    }

    #[test]
    fn round_trip() {
        let tenant = TenantId::new();
        let (nonce, ciphertext) = key(1).encrypt(tenant, "example-password", "hunter2");
        assert!(!ciphertext.windows(7).any(|w| w == b"hunter2"));
        assert_eq!(
            key(1)
                .decrypt(tenant, "example-password", &nonce, &ciphertext)
                .unwrap(),
            "hunter2"
        );
    }

    #[test]
    fn nonces_are_fresh() {
        let tenant = TenantId::new();
        let a = key(1).encrypt(tenant, "token", "same");
        let b = key(1).encrypt(tenant, "token", "same");
        assert_ne!(a.0, b.0);
        assert_ne!(a.1, b.1);
    }

    #[test]
    fn binds_ciphertext_to_tenant_name_and_key() {
        let tenant = TenantId::new();
        let (nonce, ciphertext) = key(1).encrypt(tenant, "token", "value");
        assert!(key(1).decrypt(tenant, "token", &nonce, &ciphertext).is_ok());
        assert!(
            key(1)
                .decrypt(TenantId::new(), "token", &nonce, &ciphertext)
                .is_err()
        );
        assert!(
            key(1)
                .decrypt(tenant, "other", &nonce, &ciphertext)
                .is_err()
        );
        assert!(
            key(2)
                .decrypt(tenant, "token", &nonce, &ciphertext)
                .is_err()
        );
        let mut tampered = ciphertext.clone();
        tampered[0] ^= 1;
        assert!(key(1).decrypt(tenant, "token", &nonce, &tampered).is_err());
        assert!(
            key(1)
                .decrypt(tenant, "token", &nonce[..8], &ciphertext)
                .is_err()
        );
    }

    #[test]
    fn key_parsing_and_redaction() {
        assert_eq!(SecretsKey::from_base64("c2hvcnQ=").unwrap_err(), InvalidKey);
        assert_eq!(SecretsKey::from_base64("***").unwrap_err(), InvalidKey);
        assert!(!format!("{:?}", key(7)).contains("BwcH"));
    }
}
