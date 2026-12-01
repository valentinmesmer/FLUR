// SPDX-License-Identifier: MIT

//! Pairing codes (rule K1): 8 characters of a 32-symbol alphabet without
//! ambiguous characters (no `0`, `1`, `I`, `O`), valid for 10 minutes, single
//! use. Only the SHA-256 of the normalized code is stored.

use chrono::Duration;

use crate::auth::token::hash_token;

/// The code alphabet: base32-sized (32 symbols), without `0 1 I O`.
const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Characters of a pairing code.
pub const CODE_LEN: usize = 8;

/// How long a pairing code stays valid.
#[must_use]
pub fn validity() -> Duration {
    Duration::minutes(10)
}

/// A fresh random code (40 bits).
#[must_use]
pub fn generate() -> String {
    let mut bytes = [0u8; CODE_LEN];
    rand::fill(&mut bytes);
    // 256 is a multiple of 32: masking keeps the distribution uniform.
    bytes
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(b & 31)]))
        .collect()
}

/// Brings user input into canonical form (upper case, without spaces and
/// dashes) and checks its shape; `None` for anything that cannot be a code.
#[must_use]
pub fn normalize(input: &str) -> Option<String> {
    let code: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (code.len() == CODE_LEN && code.bytes().all(|b| ALPHABET.contains(&b))).then_some(code)
}

/// The value stored in `kiosk_device.pairing_code_hash`.
#[must_use]
pub fn hash(normalized: &str) -> Vec<u8> {
    hash_token(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_codes_are_eight_unambiguous_characters_and_pass_normalize() {
        for _ in 0..200 {
            let code = generate();
            assert_eq!(code.len(), 8);
            assert!(!code.contains(['0', '1', 'I', 'O']), "{code}");
            assert_eq!(normalize(&code).as_deref(), Some(code.as_str()));
        }
        assert_ne!(generate(), generate());
    }

    #[test]
    fn normalize_accepts_case_spaces_and_dashes_and_rejects_the_rest() {
        assert_eq!(normalize("abcd-2345").as_deref(), Some("ABCD2345"));
        assert_eq!(normalize(" ab cd 23 45 ").as_deref(), Some("ABCD2345"));
        assert_eq!(normalize("ABCD234"), None);
        assert_eq!(normalize("ABCD23456"), None);
        // Ambiguous characters are not part of the alphabet.
        assert_eq!(normalize("ABCD2340"), None);
        assert_eq!(normalize("ABCD234I"), None);
        assert_eq!(normalize(""), None);
    }

    #[test]
    fn hashing_is_stable_and_distinct() {
        assert_eq!(hash("ABCD2345"), hash("ABCD2345"));
        assert_ne!(hash("ABCD2345"), hash("ABCD2346"));
        assert_eq!(hash("ABCD2345").len(), 32);
    }
}
