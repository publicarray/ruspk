use crate::api::server_error;
use crate::claims::{self, Claims};
use crate::models::*;
use crate::{AppData, ratelimit};
use actix_web::dev::ServiceRequest;
use actix_web::{Error, HttpRequest, HttpResponse, error, get, post, web};
use actix_web_grants::permissions::AttachPermissions;
use actix_web_grants::proc_macro::has_any_role;
use actix_web_httpauth::extractors::bearer::BearerAuth;
use anyhow::Result;

#[derive(Deserialize)]
pub struct Auth {
    username: Option<String>,
    email: Option<String>,
    password: String,
}

/// Accept the token of an active user whose password has not changed since, and
/// attach the user's current roles.
pub async fn validator(
    req: ServiceRequest,
    credentials: BearerAuth,
) -> Result<ServiceRequest, (Error, ServiceRequest)> {
    match authenticate(&req, credentials.token()).await {
        Ok(roles) => {
            req.attach(roles);
            Ok(req)
        }
        // required by `actix-web-httpauth` validator signature
        Err(e) => Err((e, req)),
    }
}

async fn authenticate(req: &ServiceRequest, token: &str) -> Result<Vec<String>, Error> {
    let claims = claims::decode_jwt(token)?;
    let data = req
        .app_data::<web::Data<AppData>>()
        .cloned()
        .ok_or_else(|| server_error(anyhow::anyhow!("no application data")))?;
    let roles = web::block(move || {
        let conn = &mut *data.pool.get()?;
        let account = Account::by_username(conn, &claims.username)?
            .filter(|account| account.active && account.session() == claims.session);
        anyhow::Ok(match account {
            Some(account) => Some(account.roles(conn)?),
            None => None,
        })
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(|| error::ErrorUnauthorized("session has ended"))?;
    Ok(roles
        .into_iter()
        .map(|role| format!("ROLE_{}", role.name.to_uppercase()))
        .collect())
}

/// Refuse clients that send too many requests.
pub fn limit(req: &HttpRequest, data: &AppData, limit: &ratelimit::Limit) -> Result<(), Error> {
    let client = ratelimit::client(req);
    if data.limiter.allow(limit, client.clone()) {
        return Ok(());
    }
    warn!("Too many {} requests from {client}", limit.name);
    Err(error::ErrorTooManyRequests(
        "Too many attempts, please try again later.",
    ))
}

/// Login with `username` or `email` and `password`. Returns a token for the
/// `Authorization: Bearer` header.
#[post("/login")]
pub async fn login(req: HttpRequest, info: web::Json<Auth>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    limit(&req, &data, &ratelimit::LOGIN)?;
    let account = web::block(move || {
        let conn = &mut *data.pool.get()?;
        anyhow::Ok(Account::login(
            conn,
            info.username.as_deref(),
            info.email.as_deref(),
            &info.password,
        )?)
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(|| error::ErrorUnauthorized("invalid credentials"))?;
    let session = account.session();
    Ok(HttpResponse::Ok().json(claims::create_jwt(Claims::new(account.username, session))?))
}

/// Replace the API key of the current user, as on spkrepo's profile page.
#[post("/profile/api_key")]
#[has_any_role("DEVELOPER")]
pub async fn generate_api_key(data: web::Data<AppData>, credentials: BearerAuth) -> Result<HttpResponse, Error> {
    let username = claims::decode_jwt(credentials.token())?.username;
    let api_key = web::block(move || anyhow::Ok(User::generate_api_key(&mut *data.pool.get()?, &username)?))
        .await?
        .map_err(server_error)?
        .ok_or_else(|| error::ErrorForbidden("user is disabled"))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "api_key": api_key })))
}

#[get("/profile")]
pub async fn profile(data: web::Data<AppData>, credentials: BearerAuth) -> Result<HttpResponse, Error> {
    let username = claims::decode_jwt(credentials.token())?.username;
    let profile = web::block(move || {
        let conn = &mut *data.pool.get()?;
        anyhow::Ok(match Account::by_username(conn, &username)? {
            Some(account) => {
                let roles = account.roles(conn)?;
                Some(account.into_profile(roles))
            }
            None => None,
        })
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(|| error::ErrorNotFound("user not found"))?;
    Ok(HttpResponse::Ok().json(profile))
}
