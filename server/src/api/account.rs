//! Registration, e-mail confirmation and passwords, with the rules of spkrepo.
//!
//! Responses never tell whether an account exists.

use crate::api::auth::limit;
use crate::api::server_error;
use crate::claims::{self, Claims, Purpose};
use crate::models::Account;
use crate::{AppData, mail, password, ratelimit};
use actix_web::error::{ErrorServiceUnavailable, ErrorUnprocessableEntity};
use actix_web::{Error, HttpRequest, HttpResponse, get, post, web};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use chrono::Duration;
use lazy_static::lazy_static;

const RESET_HOURS: i64 = 24;
const CONFIRM_HOURS: i64 = 48;
const MIN_PASSWORD: usize = 8;
const MAX_PASSWORD: usize = 1000;
const MIN_USERNAME: usize = 4;
/// Size of the column
pub const MAX_USERNAME: usize = 50;
const MAX_EMAIL: usize = 254;

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

lazy_static! {
    static ref TURNSTILE_SITE_KEY: Option<String> = var("TURNSTILE_SITE_KEY");
    static ref TURNSTILE_SECRET_KEY: Option<String> = var("TURNSTILE_SECRET_KEY");
    static ref TURNSTILE_HOSTNAME: Option<String> = var("TURNSTILE_HOSTNAME");
    static ref TURNSTILE_VERIFY_URL: String = var("TURNSTILE_VERIFY_URL")
        .unwrap_or_else(|| "https://challenges.cloudflare.com/turnstile/v0/siteverify".to_string());
}

/// Like spkrepo, only accept registrations that are protected from bots.
fn registration_open() -> bool {
    TURNSTILE_SECRET_KEY.is_some() && TURNSTILE_SITE_KEY.is_some() && mail::is_configured()
}

/// What the web UI has to know about the server
#[get("/api/settings")]
pub async fn settings() -> HttpResponse {
    HttpResponse::Ok().json(serde_json::json!({
        "mail": mail::is_configured(),
        "registration": registration_open(),
        "turnstile_site_key": *TURNSTILE_SITE_KEY,
    }))
}

fn message(text: &str) -> HttpResponse {
    HttpResponse::Ok().json(serde_json::json!({ "message": text }))
}

fn require_mail() -> Result<(), Error> {
    if mail::is_configured() {
        return Ok(());
    }
    error!("Mail needs SMTP_SERVER, SMTP_FROM and PUBLIC_URL");
    Err(ErrorServiceUnavailable("This server cannot send e-mail"))
}

pub fn check_password(password: &str) -> Result<(), Error> {
    match password.chars().count() {
        n if n < MIN_PASSWORD => Err(ErrorUnprocessableEntity(format!(
            "The password needs at least {MIN_PASSWORD} characters."
        ))),
        n if n > MAX_PASSWORD => Err(ErrorUnprocessableEntity("The password is too long.")),
        _ => Ok(()),
    }
}

pub fn check_username(username: &str) -> Result<(), Error> {
    let length = username.chars().count();
    if !(MIN_USERNAME..=MAX_USERNAME).contains(&length) || username.chars().any(char::is_control) {
        return Err(ErrorUnprocessableEntity(format!(
            "The username needs {MIN_USERNAME} to {MAX_USERNAME} characters."
        )));
    }
    Ok(())
}

pub fn check_email(email: &str) -> Result<(), Error> {
    if email.len() > MAX_EMAIL || email.parse::<lettre::Address>().is_err() {
        return Err(ErrorUnprocessableEntity("This is not a valid e-mail address."));
    }
    Ok(())
}

fn send_confirmation(account: &Account) -> Result<(), Error> {
    let token = claims::create_link_token(
        Purpose::Confirm,
        account.id,
        account.confirm_check(),
        Duration::hours(CONFIRM_HOURS),
    )?;
    let body = format!(
        "Welcome {}!\n\nOpen this link to confirm your e-mail address:\n\n{}\n\n\
         It works for {CONFIRM_HOURS} hours. An administrator has to activate your account before you can log in.\n\n\
         If you did not register, you can ignore this message.\n",
        account.username,
        mail::link(&format!("confirm?t={token}"))
    );
    mail::send(
        account.email.clone(),
        "SynoCommunity: confirm your e-mail address",
        body,
    );
    Ok(())
}

#[derive(Deserialize)]
pub struct Email {
    email: String,
}

async fn find(data: web::Data<AppData>, email: String) -> Result<Option<Account>, Error> {
    web::block(move || anyhow::Ok(Account::by_email(&mut *data.pool.get()?, email.trim())?))
        .await?
        .map_err(server_error)
}

/// Send a link to set a new password.
#[post("/newreset")]
pub async fn request_reset(
    req: HttpRequest,
    info: web::Json<Email>,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    limit(&req, &data, &ratelimit::RESET)?;
    require_mail()?;
    if let Some(account) = find(data, info.into_inner().email).await?.filter(|a| a.active) {
        let token = claims::create_link_token(
            Purpose::Reset,
            account.id,
            account.reset_check(),
            Duration::hours(RESET_HOURS),
        )?;
        let body = format!(
            "Hello {}!\n\nOpen this link to set a new password:\n\n{}\n\n\
             It works once and for {RESET_HOURS} hours. If you did not ask for it, you can ignore this message.\n",
            account.username,
            mail::link(&format!("reset?t={token}"))
        );
        mail::send(account.email, "SynoCommunity: reset your password", body);
    }
    Ok(message(
        "If there is an active account with this address, a link to set a new password is on its way.",
    ))
}

#[derive(Deserialize)]
pub struct Reset {
    token: String,
    password: String,
    password_confirmation: String,
}

/// Set a new password with the link from the mail.
#[post("/reset")]
pub async fn reset(info: web::Json<Reset>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let invalid = || ErrorUnprocessableEntity("This link is invalid or has expired.");
    let link = claims::decode_link_token(Purpose::Reset, &info.token).ok_or_else(invalid)?;
    if info.password != info.password_confirmation {
        return Err(ErrorUnprocessableEntity("The passwords do not match."));
    }
    check_password(&info.password)?;
    let (account, had_key) = web::block(move || {
        let conn = &mut *data.pool.get()?;
        let account = Account::by_id(conn, link.user_id)?.filter(|a| a.active && a.reset_check() == link.check);
        let Some(account) = account else { return Ok(None) };
        let changed = account.set_password(conn, &password::hash(&info.password)?, true)?;
        if changed.is_some() {
            // the link could only be read by the owner of the address
            account.confirm(conn)?;
        }
        anyhow::Ok(changed.map(|changed| (changed, account.api_key.is_some())))
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(invalid)?;
    let key_note = if had_key { KEY_REVOKED } else { "" };
    notify_password_change(&account, key_note);
    Ok(message(&format!("Your password has been changed.{key_note}")))
}

const KEY_REVOKED: &str = " Your API key no longer works, generate a new one in your profile to publish packages.";

fn notify_password_change(account: &Account, key_note: &str) {
    if mail::is_configured() {
        let body = format!(
            "Hello {}!\n\nYour password has been changed.{key_note} If this was not you, set a new one here:\n\n{}\n",
            account.username,
            mail::link("login")
        );
        mail::send(
            account.email.clone(),
            "SynoCommunity: your password has been changed",
            body,
        );
    }
}

#[derive(Deserialize)]
pub struct ChangePassword {
    password: String,
    new_password: String,
}

/// Change the password of the current user. This ends all sessions, so the
/// response has a new token.
#[post("/profile/password")]
pub async fn change_password(
    req: HttpRequest,
    info: web::Json<ChangePassword>,
    data: web::Data<AppData>,
    credentials: BearerAuth,
) -> Result<HttpResponse, Error> {
    limit(&req, &data, &ratelimit::LOGIN)?;
    check_password(&info.new_password)?;
    if info.password == info.new_password {
        return Err(ErrorUnprocessableEntity(
            "The new password is the same as the current one.",
        ));
    }
    let username = claims::decode_jwt(credentials.token())?.username;
    let account = web::block(move || {
        let conn = &mut *data.pool.get()?;
        match Account::login(conn, Some(&username), None, &info.password)? {
            Some(account) => anyhow::Ok(account.set_password(conn, &password::hash(&info.new_password)?, false)?),
            None => Ok(None),
        }
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(|| ErrorUnprocessableEntity("The current password is wrong."))?;
    notify_password_change(&account, "");
    let session = account.session();
    Ok(HttpResponse::Ok().json(claims::create_jwt(Claims::new(account.username, session))?))
}

#[derive(Deserialize)]
pub struct Register {
    username: String,
    email: String,
    password: String,
    /// Hidden in the form: only bots fill it in
    #[serde(default)]
    website: String,
    /// Answer of Cloudflare's widget
    #[serde(default)]
    turnstile: String,
}

#[post("/register")]
pub async fn register(
    req: HttpRequest,
    info: web::Json<Register>,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    limit(&req, &data, &ratelimit::REGISTER)?;
    if !registration_open() {
        return Err(ErrorServiceUnavailable("Registration is closed"));
    }
    let info = info.into_inner();
    let (username, email) = (info.username.trim().to_string(), info.email.trim().to_string());
    if !info.website.is_empty() {
        warn!("Registration by a bot from {}", ratelimit::client(&req));
        return Err(ErrorUnprocessableEntity("Please leave the website empty."));
    }
    check_username(&username)?;
    check_email(&email)?;
    check_password(&info.password)?;
    if !verify_turnstile(&info.turnstile, &req).await {
        return Err(ErrorUnprocessableEntity("Bot verification failed. Please try again."));
    }
    let account = web::block(move || {
        // also for existing accounts, so that they do not answer faster
        let hash = password::hash(&info.password)?;
        anyhow::Ok(Account::register(&mut *data.pool.get()?, &username, &email, &hash)?)
    })
    .await?
    .map_err(server_error)?;
    match account {
        Some(account) => send_confirmation(&account)?,
        // no mail, as in spkrepo: it could be used to bother people
        None => info!("Registration with an existing username or address"),
    }
    Ok(message(
        "Thank you! If the username and address are not in use yet, a link to confirm the address is on its way.",
    ))
}

async fn verify_turnstile(token: &str, req: &HttpRequest) -> bool {
    let Some(secret) = TURNSTILE_SECRET_KEY.as_deref().filter(|_| !token.is_empty()) else {
        return false;
    };
    let client = awc::Client::builder()
        .connector(awc::Connector::new().rustls(std::sync::Arc::new(crate::utils::rustls_client_config())))
        .timeout(std::time::Duration::from_secs(10))
        .finish();
    let remote_ip = ratelimit::address(req).map(|ip| ip.to_string()).unwrap_or_default();
    let form = [("secret", secret), ("response", token), ("remoteip", &remote_ip)];
    let result: serde_json::Value = match client.post(TURNSTILE_VERIFY_URL.as_str()).send_form(&form).await {
        Ok(mut response) => match response.json().await {
            Ok(result) => result,
            Err(e) => {
                error!("Turnstile sent an unexpected response: {e}");
                return false;
            }
        },
        Err(e) => {
            error!("Turnstile did not respond: {e}");
            return false;
        }
    };
    turnstile_ok(&result, TURNSTILE_HOSTNAME.as_deref())
}

fn turnstile_ok(result: &serde_json::Value, hostname: Option<&str>) -> bool {
    result["success"] == true && hostname.is_none_or(|expected| result["hostname"] == expected)
}

/// Send the confirmation link again.
#[post("/newconfirm")]
pub async fn request_confirmation(
    req: HttpRequest,
    info: web::Json<Email>,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    limit(&req, &data, &ratelimit::CONFIRM)?;
    require_mail()?;
    let account = find(data, info.into_inner().email).await?;
    if let Some(account) = account.filter(|a| a.confirmed_at.is_none()) {
        send_confirmation(&account)?;
    }
    Ok(message(
        "If there is an account with this address that is not confirmed yet, a new link is on its way.",
    ))
}

#[derive(Deserialize)]
pub struct Token {
    token: String,
}

/// Confirm an address with the link from the mail.
#[post("/confirm")]
pub async fn confirm(info: web::Json<Token>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let invalid = || ErrorUnprocessableEntity("This link is invalid or has expired.");
    let link = claims::decode_link_token(Purpose::Confirm, &info.token).ok_or_else(invalid)?;
    let active = web::block(move || {
        let conn = &mut *data.pool.get()?;
        let account = Account::by_id(conn, link.user_id)?.filter(|a| a.confirm_check() == link.check);
        let Some(account) = account else { return Ok(None) };
        account.confirm(conn)?;
        anyhow::Ok(Some(account.active))
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(invalid)?;
    Ok(message(if active {
        "Your e-mail address is confirmed. You can log in now."
    } else {
        "Your e-mail address is confirmed. You can log in once an administrator has activated your account."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn turnstile_answers() {
        let good = json!({"success": true, "hostname": "example.com"});
        assert!(turnstile_ok(&good, None));
        assert!(turnstile_ok(&good, Some("example.com")));
        assert!(!turnstile_ok(&good, Some("example.org")));
        assert!(!turnstile_ok(&json!({"success": false}), None));
        assert!(!turnstile_ok(&json!({}), None));
    }
}
