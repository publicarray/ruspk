//! Password hashes compatible with spkrepo (Flask-Security).
//!
//! Flask-Security first runs the password through HMAC-SHA512 keyed with
//! `SECURITY_PASSWORD_SALT`. Set `PASSWORD_SALT` to the same value to accept
//! those accounts; hashes made without it keep working.

use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha512;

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
    verify_with(password, hash, std::env::var("PASSWORD_SALT").ok().as_deref())
}

fn verify_with(password: &str, hash: &str, salt: Option<&str>) -> bool {
    salt.is_some_and(|salt| matches(&hmac(password, salt), hash)) || matches(password, hash)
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
    fn accepts_plain_bcrypt() {
        let hash = bcrypt::hash("s3cret", 4).unwrap();
        assert!(verify_with("s3cret", &hash, None));
        assert!(verify_with("s3cret", &hash, Some("salt")));
        assert!(!verify_with("s3cret", "garbage", None));
    }
}
