//! Two-factor login with an authenticator app (TOTP, RFC 6238) and recovery codes.
//!
//! The state of a user is JSON in `user.ruspk_two_factor`, the only column that
//! spkrepo does not have. The secret is encrypted with a key made from
//! `JWT_SECRET`, so a copy of the database is not enough to generate codes.

use crate::DbId;
use crate::claims::JWT_SECRET;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{Engine, engine::general_purpose::STANDARD};
use hmac::{Hmac, Mac};
use lazy_static::lazy_static;
use rand::Rng;
use rand::rngs::OsRng;
use sha1::Sha1;
use sha2::{Digest, Sha256};

const ISSUER: &str = "SynoCommunity";
const STEP_SECONDS: i64 = 30;
const SECRET_BYTES: usize = 20;
const NONCE_BYTES: usize = 12;
const RECOVERY_CODES: usize = 10;
/// 80 random bits: a fast hash is enough to store them
const RECOVERY_LENGTH: usize = 16;
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const ROLES: [&str; 3] = ["admin", "package_admin", "developer"];

#[derive(Debug, PartialEq)]
enum Required {
    Roles(Vec<String>),
    All,
}

lazy_static! {
    static ref REQUIRED: Required = parse_required(&std::env::var("TWO_FACTOR_REQUIRED").unwrap_or_default())
        .unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2);
        });
}

/// `all`, or roles separated by commas. A typo must not turn the protection off.
fn parse_required(value: &str) -> Result<Required, String> {
    let names: Vec<String> = value
        .split(',')
        .map(|name| name.trim().to_lowercase())
        .filter(|name| !name.is_empty())
        .collect();
    if names == ["all"] {
        return Ok(Required::All);
    }
    match names.iter().find(|name| !ROLES.contains(&name.as_str())) {
        Some(name) => Err(format!(
            "TWO_FACTOR_REQUIRED: unknown role \"{name}\". Use all, or some of {}",
            ROLES.join(", ")
        )),
        None => Ok(Required::Roles(names)),
    }
}

/// With a random `JWT_SECRET`, nobody could log in after a restart.
pub fn is_available() -> bool {
    std::env::var("JWT_SECRET").is_ok_and(|secret| !secret.trim().is_empty())
}

/// Stop at startup if the settings would lock users out.
pub fn check_settings() {
    if *REQUIRED != Required::Roles(vec![]) && !is_available() {
        eprintln!("TWO_FACTOR_REQUIRED needs JWT_SECRET");
        std::process::exit(2);
    }
}

pub fn is_required<'a>(mut roles: impl Iterator<Item = &'a str>) -> bool {
    match &*REQUIRED {
        Required::All => true,
        Required::Roles(names) => roles.any(|role| names.iter().any(|name| name == role)),
    }
}

/// What is stored for a user
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct State {
    /// Encrypted
    secret: String,
    /// Time step of the last code, so that every code works only once
    used: i64,
    /// Hashes of the unused recovery codes
    recovery: Vec<String>,
}

fn cipher() -> Aes256Gcm {
    let key = Sha256::new()
        .chain_update(b"ruspk two-factor\0")
        .chain_update(JWT_SECRET.as_bytes())
        .finalize();
    Aes256Gcm::new(&key)
}

/// The id of the user is part of it: a secret does not work for somebody else.
fn encrypt(user: DbId, secret: &[u8]) -> String {
    let mut nonce = [0u8; NONCE_BYTES];
    OsRng.fill(&mut nonce);
    let payload = Payload {
        msg: secret,
        aad: &user.to_be_bytes(),
    };
    let encrypted = cipher()
        .encrypt(Nonce::from_slice(&nonce), payload)
        .expect("short messages can be encrypted");
    STANDARD.encode([&nonce[..], &encrypted].concat())
}

fn decrypt(user: DbId, text: &str) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(text).ok()?;
    let (nonce, encrypted) = bytes.split_at_checked(NONCE_BYTES)?;
    let payload = Payload {
        msg: encrypted,
        aad: &user.to_be_bytes(),
    };
    cipher().decrypt(Nonce::from_slice(nonce), payload).ok()
}

fn base32(bytes: &[u8]) -> String {
    bytes
        .chunks(5)
        .flat_map(|chunk| {
            let mut block = [0u8; 8];
            block[3..3 + chunk.len()].copy_from_slice(chunk);
            let bits = u64::from_be_bytes(block);
            let length = (chunk.len() * 8).div_ceil(5);
            (0..length).map(move |i| BASE32[(bits >> (35 - 5 * i)) as usize & 31] as char)
        })
        .collect()
}

fn from_base32(text: &str) -> Option<Vec<u8>> {
    let (mut bits, mut count, mut bytes) = (0u32, 0, Vec::new());
    for c in text.bytes() {
        let value = BASE32.iter().position(|b| *b == c.to_ascii_uppercase())?;
        bits = bits << 5 | value as u32;
        count += 5;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(bytes)
}

fn totp(secret: &[u8], step: i64) -> String {
    let mut mac = <Hmac<Sha1> as Mac>::new_from_slice(secret).expect("any length works");
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = (hash[19] & 15) as usize;
    let number = u32::from_be_bytes([hash[offset] & 127, hash[offset + 1], hash[offset + 2], hash[offset + 3]]);
    format!("{:06}", number % 1_000_000)
}

/// The time step of a code that was not used yet. Clocks may be off by one step.
fn find_step(secret: &[u8], code: &str, used: i64, now: i64) -> Option<i64> {
    let current = now / STEP_SECONDS;
    (current - 1..=current + 1).find(|step| *step > used && totp(secret, *step) == code)
}

fn hash_recovery(user: DbId, code: &str) -> String {
    STANDARD.encode(Sha256::digest(format!("{user}:{code}")))
}

/// People type codes with spaces, dashes and capitals.
fn normalize(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_lowercase()
}

/// What the app needs to know
#[derive(Serialize)]
pub struct Setup {
    secret: String,
    uri: String,
    /// QR code of `uri` as SVG
    qr: String,
}

pub fn setup(username: &str) -> anyhow::Result<Setup> {
    let mut bytes = [0u8; SECRET_BYTES];
    OsRng.fill(&mut bytes);
    let secret = base32(&bytes);
    let name = percent_encoding::utf8_percent_encode(username, percent_encoding::NON_ALPHANUMERIC);
    let uri = format!("otpauth://totp/{ISSUER}:{name}?secret={secret}&issuer={ISSUER}");
    let qr = svg(&uri)?;
    Ok(Setup { secret, uri, qr })
}

fn svg(text: &str) -> anyhow::Result<String> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium)?;
    let mut path = String::new();
    for y in 0..code.size() {
        for x in (0..code.size()).filter(|x| code.get_module(*x, y)) {
            path += &format!("M{},{y}h1v1h-1z", x);
        }
    }
    let size = code.size() + 8;
    Ok(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 {size} {size}" shape-rendering="crispEdges"><path fill="#fff" d="M-4-4h{size}v{size}h-{size}z"/><path d="{path}"/></svg>"##
    ))
}

impl State {
    /// `code` shows that the app has the secret from `setup`. Also returns the recovery codes.
    pub fn create(user: DbId, secret: &str, code: &str, now: i64) -> Option<(Self, Vec<String>)> {
        let secret = from_base32(secret).filter(|secret| secret.len() == SECRET_BYTES)?;
        let used = find_step(&secret, &normalize(code), 0, now)?;
        let mut state = Self {
            secret: encrypt(user, &secret),
            used,
            recovery: vec![],
        };
        let codes = state.renew_recovery(user);
        Some((state, codes))
    }

    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).expect("plain data")
    }

    pub fn recovery_left(&self) -> usize {
        self.recovery.len()
    }

    /// Replace the recovery codes
    pub fn renew_recovery(&mut self, user: DbId) -> Vec<String> {
        let codes: Vec<String> = (0..RECOVERY_CODES)
            .map(|_| {
                (0..RECOVERY_LENGTH)
                    .map(|_| BASE32[OsRng.gen_range(0..32)].to_ascii_lowercase() as char)
                    .collect()
            })
            .collect();
        self.recovery = codes.iter().map(|code| hash_recovery(user, code)).collect();
        codes
            .iter()
            .map(|code| [&code[..4], &code[4..8], &code[8..12], &code[12..]].join("-"))
            .collect()
    }

    /// Check a code of the app or a recovery code. Returns the new state, in
    /// which it cannot be used again.
    pub fn use_code(&self, user: DbId, input: &str, now: i64) -> Option<Self> {
        let code = normalize(input);
        let mut state = self.clone();
        if code.len() == RECOVERY_LENGTH {
            let hash = hash_recovery(user, &code);
            state.recovery.retain(|stored| *stored != hash);
            return (state.recovery.len() < self.recovery.len()).then_some(state);
        }
        let Some(secret) = decrypt(user, &self.secret) else {
            error!("Cannot decrypt the two-factor secret of user {user}. Was JWT_SECRET changed?");
            return None;
        };
        state.used = find_step(&secret, &code, self.used, now)?;
        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn code(secret: &str, time: i64) -> String {
        totp(&from_base32(secret).unwrap(), time / STEP_SECONDS)
    }

    #[test]
    fn codes_of_rfc_6238() {
        let secret = b"12345678901234567890";
        for (time, expected) in [
            (59, "287082"),
            (1111111109, "081804"),
            (1234567890, "005924"),
            (20000000000, "353130"),
        ] {
            assert_eq!(totp(secret, time / STEP_SECONDS), expected);
        }
        assert_eq!(base32(secret), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(base32(b"foob"), "MZXW6YQ");
        assert_eq!(from_base32("mzxw6yq").unwrap(), b"foob");
        assert!(from_base32("1").is_none());
    }

    #[test]
    fn codes_work_once_and_only_now() {
        let secret = setup("me").unwrap().secret;
        assert!(State::create(1, &secret, "000000", 0).is_none() || code(&secret, 0) == "000000");
        assert!(State::create(1, "", &code(&secret, NOW), NOW).is_none());
        let (state, _) = State::create(1, &secret, &code(&secret, NOW), NOW).unwrap();
        assert!(!state.to_text().contains(&secret));
        // the code that turned it on is used
        assert!(state.use_code(1, &code(&secret, NOW), NOW).is_none());
        let later = NOW + 300;
        for old in [-60, 60] {
            assert!(state.use_code(1, &code(&secret, later + old), later).is_none());
        }
        assert!(state.use_code(2, &code(&secret, later), later).is_none());
        assert!(state.use_code(1, "", later).is_none());
        let spaced = code(&secret, later);
        let spaced = format!(" {} {}", &spaced[..3], &spaced[3..]);
        let state = State::parse(&state.to_text())
            .unwrap()
            .use_code(1, &spaced, later)
            .unwrap();
        assert!(state.use_code(1, &spaced, later).is_none());
        assert!(state.use_code(1, &code(&secret, later + 30), later + 30).is_some());
    }

    #[test]
    fn recovery_codes_work_once() {
        let secret = setup("me").unwrap().secret;
        let (state, codes) = State::create(1, &secret, &code(&secret, NOW), NOW).unwrap();
        assert_eq!((codes.len(), codes[0].len()), (10, 19));
        assert!(state.use_code(2, &codes[3], NOW).is_none());
        let mut state = state.use_code(1, &codes[3].to_uppercase(), NOW).unwrap();
        assert_eq!(state.recovery_left(), 9);
        assert!(state.use_code(1, &codes[3], NOW).is_none());
        state.renew_recovery(1);
        assert!(state.use_code(1, &codes[4], NOW).is_none());
        // they do not need the secret, in case JWT_SECRET is lost
        let codes = state.renew_recovery(1);
        state.secret.clear();
        assert!(state.use_code(1, &codes[0], NOW).is_some());
        assert!(state.use_code(1, &code(&secret, NOW + 300), NOW + 300).is_none());
    }

    #[test]
    fn required_roles() {
        assert_eq!(parse_required("").unwrap(), Required::Roles(vec![]));
        assert_eq!(parse_required("ALL").unwrap(), Required::All);
        assert_eq!(
            parse_required("admin, developer").unwrap(),
            Required::Roles(vec!["admin".into(), "developer".into()])
        );
        assert!(parse_required("admins").is_err());
        assert!(parse_required("true").is_err());
    }
}
