use actix_web::Error;
use actix_web::error::ErrorUnauthorized;
use chrono::{Duration, Utc};
use jsonwebtoken::{self, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};

lazy_static! {
    #[derive(Copy, Clone, Debug)]
    pub static ref JWT_SECRET: String = secret_or_random(std::env::var("JWT_SECRET").ok());
    #[derive(Copy, Clone, Debug)]
    pub static ref JWT_EXPIRATION_HOURS: i64 = std::env::var("JWT_EXPIRATION_HOURS")
        .unwrap_or_else(|_| "24".to_string()) // default to 1 day expiration time
        .parse::<i64>().expect("Expected a number in hours");
}

use rand::distributions::Alphanumeric;
use rand::{Rng, thread_rng};
pub fn generate_secret() -> String {
    let mut rng = thread_rng();
    let s: String = (&mut rng)
        .sample_iter(Alphanumeric)
        .take(512 / 4) // secret length (512 bits / 4 [2 hex chars])
        .map(char::from)
        .collect();
    s
}

/// Anyone could sign tokens with an empty secret, so it counts as missing.
fn secret_or_random(secret: Option<String>) -> String {
    secret.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
        warn!("JWT_SECRET is not set: logins and links in mails end when ruspk restarts");
        generate_secret()
    })
}

/// A login. The roles are looked up for each request, so that changes to them
/// take effect at once.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Claims {
    pub username: String,
    /// `Account::session`: the token ends when the password changes
    pub session: String,
    exp: i64,
}

impl Claims {
    pub fn new(username: String, session: String) -> Self {
        Self {
            username,
            session,
            exp: (Utc::now() + Duration::hours(*JWT_EXPIRATION_HOURS)).timestamp(),
        }
    }
}

/// What a link in a mail allows
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq)]
pub(crate) enum Purpose {
    Reset,
    Confirm,
}

/// Links in mails carry all their state: spkrepo's schema has no place for it.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct LinkClaims {
    purpose: Purpose,
    pub user_id: crate::DbId,
    /// `Account::reset_check` or `Account::confirm_check`
    pub check: String,
    exp: i64,
}

fn encode<T: Serialize>(claims: &T) -> Result<String, Error> {
    let header = Header::new(Algorithm::HS512); // sha512 algorithm
    let encoding_key = EncodingKey::from_secret(JWT_SECRET.as_bytes());
    jsonwebtoken::encode(&header, claims, &encoding_key).map_err(|e| ErrorUnauthorized(e.to_string()))
}

fn decode<T: serde::de::DeserializeOwned>(token: &str) -> Result<T, Error> {
    let decoding_key = DecodingKey::from_secret(JWT_SECRET.as_bytes());
    jsonwebtoken::decode::<T>(token, &decoding_key, &Validation::new(Algorithm::HS512))
        .map(|data| data.claims)
        .map_err(|e| ErrorUnauthorized(e.to_string()))
}

/// Create a json web token (JWT)
pub(crate) fn create_jwt(claims: Claims) -> Result<String, Error> {
    encode(&claims)
}

/// Decode a json web token (JWT)
pub(crate) fn decode_jwt(token: &str) -> Result<Claims, Error> {
    decode(token)
}

pub(crate) fn create_link_token(
    purpose: Purpose,
    user_id: crate::DbId,
    check: String,
    valid: Duration,
) -> Result<String, Error> {
    let exp = (Utc::now() + valid).timestamp();
    encode(&LinkClaims {
        purpose,
        user_id,
        check,
        exp,
    })
}

pub(crate) fn decode_link_token(purpose: Purpose, token: &str) -> Option<LinkClaims> {
    decode::<LinkClaims>(token)
        .ok()
        .filter(|claims| claims.purpose == purpose)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_secret_is_replaced() {
        assert_eq!(secret_or_random(Some("mine".into())), "mine");
        for missing in [None, Some("".into()), Some(" ".into())] {
            assert_eq!(secret_or_random(missing).len(), 128);
        }
        assert_ne!(secret_or_random(None), secret_or_random(None));
    }

    #[test]
    fn tokens_only_work_for_their_purpose() {
        let reset = create_link_token(Purpose::Reset, 1, "x".into(), Duration::hours(1)).unwrap();
        assert_eq!(decode_link_token(Purpose::Reset, &reset).unwrap().user_id, 1);
        assert!(decode_link_token(Purpose::Confirm, &reset).is_none());
        assert!(decode_jwt(&reset).is_err());
        let login = create_jwt(Claims::new("me".into(), "x".into())).unwrap();
        assert!(decode_link_token(Purpose::Reset, &login).is_none());
        let old = create_link_token(Purpose::Reset, 1, "x".into(), Duration::hours(-1)).unwrap();
        assert!(decode_link_token(Purpose::Reset, &old).is_none());
    }
}
