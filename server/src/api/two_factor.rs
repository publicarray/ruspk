//! Turn two-factor login on and off under Profile.

use crate::api::auth::limit;
use crate::api::server_error;
use crate::claims::{self, Claims};
use crate::models::Account;
use crate::two_factor::{self, State};
use crate::{AppData, mail, ratelimit};
use actix_web::error::{ErrorConflict, ErrorServiceUnavailable, ErrorTooManyRequests, ErrorUnprocessableEntity};
use actix_web::{Error, HttpRequest, HttpResponse, post, web};
use actix_web_httpauth::extractors::bearer::BearerAuth;
use chrono::Utc;

/// Check a code of the app or a recovery code, and mark it as used. The limit is
/// per account: with a known password, codes could be guessed from many addresses.
pub async fn use_code(data: &web::Data<AppData>, account: &Account, code: String) -> Result<bool, Error> {
    let key = account.id.to_string();
    if !data.limiter.allow(&ratelimit::CODE, key.clone()) {
        warn!("Too many two-factor codes for user {}", account.id);
        return Err(ErrorTooManyRequests("Too many codes, please try again in an hour."));
    }
    let (shared, account) = (data.clone(), account.clone());
    let valid = web::block(move || anyhow::Ok(account.use_code(&mut *shared.pool.get()?, &code)?))
        .await?
        .map_err(server_error)?;
    if valid {
        data.limiter.forget(&ratelimit::CODE, key);
    }
    Ok(valid)
}

async fn current(data: &web::Data<AppData>, credentials: &BearerAuth) -> Result<Account, Error> {
    let username = claims::decode_jwt(credentials.token())?.username;
    let shared = data.clone();
    web::block(move || anyhow::Ok(Account::by_username(&mut *shared.pool.get()?, &username)?))
        .await?
        .map_err(server_error)?
        .ok_or_else(|| actix_web::error::ErrorNotFound("user not found"))
}

fn check_can_enable(account: &Account) -> Result<(), Error> {
    if !two_factor::is_available() {
        return Err(ErrorServiceUnavailable(
            "Two-factor login needs JWT_SECRET on the server",
        ));
    }
    if account.two_factor.is_some() {
        return Err(ErrorConflict("Two-factor login is already on."));
    }
    Ok(())
}

fn notify(account: &Account, state: &str) {
    if mail::is_configured() {
        let body = format!(
            "Hello {}!\n\nTwo-factor login is now {state} for your account. If this was not you, change your password here:\n\n{}\n",
            account.username,
            mail::link("login")
        );
        mail::send(account.email.clone(), "SynoCommunity: two-factor login", body);
    }
}

/// A new secret for the app. Nothing is stored before `enable`.
#[post("/profile/two_factor/setup")]
pub async fn setup(data: web::Data<AppData>, credentials: BearerAuth) -> Result<HttpResponse, Error> {
    let account = current(&data, &credentials).await?;
    check_can_enable(&account)?;
    Ok(HttpResponse::Ok().json(two_factor::setup(&account.username).map_err(server_error)?))
}

#[derive(Deserialize)]
pub struct Enable {
    password: String,
    secret: String,
    code: String,
}

/// Needs the password, so that nobody can do it with a session they found open.
/// Ends all sessions, which did not need a code, and returns a new token.
#[post("/profile/two_factor")]
pub async fn enable(
    req: HttpRequest,
    info: web::Json<Enable>,
    data: web::Data<AppData>,
    credentials: BearerAuth,
) -> Result<HttpResponse, Error> {
    limit(&req, &data, &ratelimit::LOGIN)?;
    let account = current(&data, &credentials).await?;
    check_can_enable(&account)?;
    let Some((state, codes)) = State::create(account.id, &info.secret, &info.code, Utc::now().timestamp()) else {
        return Err(ErrorUnprocessableEntity(
            "This code is not valid. Check that the clock of your phone is right.",
        ));
    };
    let changed = web::block(move || {
        let conn = &mut *data.pool.get()?;
        match Account::login(conn, Some(&account.username), None, &info.password)? {
            Some(account) => anyhow::Ok(account.enable_two_factor(conn, &state)?),
            None => Ok(None),
        }
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(|| ErrorUnprocessableEntity("The password is wrong."))?;
    notify(&changed, "on");
    let session = changed.session();
    let token = claims::create_jwt(Claims::new(changed.username, session))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "token": token, "recovery_codes": codes })))
}

#[derive(Deserialize)]
pub struct Code {
    code: String,
}

async fn confirmed(data: &web::Data<AppData>, credentials: &BearerAuth, code: Code) -> Result<Account, Error> {
    let account = current(data, credentials).await?;
    if account.two_factor.is_none() {
        return Err(ErrorConflict("Two-factor login is not on."));
    }
    if !use_code(data, &account, code.code).await? {
        return Err(ErrorUnprocessableEntity(
            "This code is not valid. Every code works only once.",
        ));
    }
    Ok(account)
}

#[post("/profile/two_factor/disable")]
pub async fn disable(
    info: web::Json<Code>,
    data: web::Data<AppData>,
    credentials: BearerAuth,
) -> Result<HttpResponse, Error> {
    let account = confirmed(&data, &credentials, info.into_inner()).await?;
    let id = account.id;
    web::block(move || anyhow::Ok(Account::disable_two_factor(&mut *data.pool.get()?, &[id])?))
        .await?
        .map_err(server_error)?;
    notify(&account, "off");
    Ok(HttpResponse::Ok().json(1))
}

#[post("/profile/two_factor/recovery_codes")]
pub async fn renew_recovery(
    info: web::Json<Code>,
    data: web::Data<AppData>,
    credentials: BearerAuth,
) -> Result<HttpResponse, Error> {
    let account = confirmed(&data, &credentials, info.into_inner()).await?;
    let codes = web::block(move || anyhow::Ok(account.renew_recovery(&mut *data.pool.get()?)?))
        .await?
        .map_err(server_error)?
        .ok_or_else(|| ErrorConflict("Something else changed at the same time, please try again."))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "recovery_codes": codes })))
}
