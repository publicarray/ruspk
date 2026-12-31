//! Password hashes compatible with spkrepo (Flask-Security).
//!
//! Flask-Security first runs the password through HMAC-SHA512 keyed with
//! `SECURITY_PASSWORD_SALT`. Set `PASSWORD_SALT` to the same value to accept
//! those accounts; hashes made without it keep working.

use base64::Engine;
use hmac::{Hmac, Mac};
use lazy_static::lazy_static;
use sha2::Sha512;
use unicode_normalization::UnicodeNormalization;

/// Rounds used by spkrepo (passlib's default for sha512_crypt)
const ROUNDS: usize = 656_000;

lazy_static! {
    static ref PASSWORD_SALT: Option<String> = std::env::var("PASSWORD_SALT").ok();
    static ref UNKNOWN_USER: String = hash("").expect("hashing works");
}

fn hmac(password: &str, salt: &str) -> String {
    let mut mac = Hmac::<Sha512>::new_from_slice(salt.as_bytes()).expect("HMAC accepts any key length");
    mac.update(password.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())
}

fn matches(password: &str, hash: &str) -> bool {
    if hash.starts_with("$6$") {
        sha_crypt::sha512_check(password, hash).is_ok()
    } else {
        bcrypt::verify(password, hash).unwrap_or(false)
    }
}

pub fn verify(password: &str, hash: &str) -> bool {
    verify_with(password, hash, PASSWORD_SALT.as_deref())
}

/// Take as long as `verify`, so that the time does not show which users exist.
pub fn verify_unknown_user(password: &str) {
    verify(password, &UNKNOWN_USER);
}

/// A hash that spkrepo accepts too when `PASSWORD_SALT` is its salt.
pub fn hash(password: &str) -> anyhow::Result<String> {
    hash_with(password, PASSWORD_SALT.as_deref(), ROUNDS)
}

fn hash_with(password: &str, salt: Option<&str>, rounds: usize) -> anyhow::Result<String> {
    let mut password: String = password.nfkd().collect();
    if let Some(salt) = salt {
        password = hmac(&password, salt);
    }
    let params = sha_crypt::Sha512Params::new(rounds).map_err(|e| anyhow::anyhow!("{e:?}"))?;
    sha_crypt::sha512_simple(&password, &params).map_err(|e| anyhow::anyhow!("{e:?}"))
}

fn verify_with(password: &str, hash: &str, salt: Option<&str>) -> bool {
    // Flask-Security normalizes passwords, older versions of ruspk did not
    let normalized: String = password.nfkd().collect();
    salt.is_some_and(|salt| matches(&hmac(&normalized, salt), hash))
        || matches(password, hash)
        || (normalized != password && matches(&normalized, hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_spkrepo_hashes() {
        // created with flask_security.hash_password("s3cret"), salt "password-salt"
        for hash in include_str!("../tests/flask_hashes.txt").lines() {
            assert!(verify_with("s3cret", hash, Some("password-salt")), "{hash}");
            assert!(!verify_with("wrong", hash, Some("password-salt")));
            assert!(!verify_with("s3cret", hash, Some("other")));
            assert!(!verify_with("s3cret", hash, None));
        }
    }

    #[test]
    fn accepts_own_hashes() {
        for salt in [None, Some("password-salt")] {
            let hash = hash_with("pa\u{df}w\u{f6}rd", salt, 1000).unwrap();
            assert!(hash.starts_with("$6$rounds=1000$"), "{hash}");
            // the same letters, typed as separate accents
            assert!(verify_with("pa\u{df}wo\u{308}rd", &hash, salt));
            assert!(!verify_with("password", &hash, salt));
        }
    }

    #[test]
    fn accepts_plain_bcrypt() {
        let hash = bcrypt::hash("s3cret", 4).unwrap();
        assert!(verify_with("s3cret", &hash, None));
        assert!(verify_with("s3cret", &hash, Some("salt")));
        assert!(!verify_with("s3cret", "garbage", None));
    }
}
