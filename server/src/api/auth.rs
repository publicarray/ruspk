use crate::AppData;
use crate::api::server_error;
use crate::{claims, models::*};
use actix_web::{Error, HttpResponse, error, get, post, web};
use anyhow::Result;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Auth {
    username: Option<String>,
    email: Option<String>,
    // token: Option<String>,
    password: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct NewResetRequest {
    email: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ResetRequest {
    token: String,
    password: String,
    password_confirmation: String,
}

use crate::claims::Claims;
use actix_web::dev::ServiceRequest;
use actix_web_grants::permissions::AttachPermissions;
use actix_web_grants::proc_macro::has_any_role;
use actix_web_httpauth::extractors::bearer::BearerAuth;

// https://github.com/DDtKey/actix-web-grants/blob/main/examples/jwt-httpauth/src/main.rs
pub async fn validator(
    req: ServiceRequest,
    credentials: BearerAuth,
) -> Result<ServiceRequest, (Error, ServiceRequest)> {
    // We just get permissions from JWT
    let result = claims::decode_jwt(credentials.token());
    match result {
        Ok(claims) => {
            trace!("{:?}", claims);
            req.attach(claims.permissions);
            Ok(req)
        }
        // required by `actix-web-httpauth` validator signature
        Err(e) => Err((e, req)),
    }
}

// Login handler for generating a token.
// cURL example:
// ```sh
//  curl --location --request POST 'http://localhost:8080/token' \
//   --header 'Content-Type: application/json' \
//   --data-raw '{
//       "username": "JohnDoe",
//       "permissions": ["ROLE_ADMIN"]
//   }'
// ```
#[post("/login")]
pub async fn login(info: web::Json<Auth>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let user_info = info.into_inner();
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let (user, roles) =
        web::block(move || User::login(&mut conn, &user_info.username, &user_info.email, &user_info.password))
            .await
            .map_err(|e| {
                debug!("{}", e);
                error::ErrorInternalServerError(e)
            })?
            .map_err(|_| error::ErrorUnauthorized("invalid credentials"))?;

    // [(role_ + role.name).to_uppercase()]
    let role_str = roles
        .into_iter()
        .map(|x| ("role_".to_owned() + x.name.as_str()).to_uppercase())
        .collect::<Vec<_>>();
    // Create a JWT
    let claims = Claims::new(user.username, role_str);
    let jwt = claims::create_jwt(claims)?;

    // Return token for work with example handlers
    Ok(HttpResponse::Ok().json(jwt))
}

#[post("/newreset")]
pub async fn new_reset(info: web::Json<NewResetRequest>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let user_info = info.into_inner();
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let (_user, _roles) = web::block(move || User::send_reset_link(&mut conn, &user_info.email))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?;

    // Return token for work with example handlers
    Ok(HttpResponse::Ok().json(""))
}

// #[post("/reset")]
// pub async fn reset(info: web::Json<ResetRequest>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
//     let reset_info = info.into_inner();
//     debug!("{:?}", reset_info);
//     if (&reset_info.password != &reset_info.password_confirmation) {
//         Ok(HttpResponse::NotFound().json("Passwords don't Match"));
//     }
//     let mut conn = data.pool.get().expect("couldn't get db connection from pool");
//     let (_user, _roles) = web::block(move || User::reset_password_from_token(&mut conn, &reset_info.token, &reset_info.password))
//         .await
//         .map_err(|e| {
//             debug!("{}", e);
//             error::ErrorInternalServerError(e)
//         })?
//         .map_err(|e| {
//             debug!("{}", e);
//             error::ErrorInternalServerError(e)
//         })?;

//     // Return token for work with example handlers
//     Ok(HttpResponse::Ok().json(""))
// }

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
    let claims = claims::decode_jwt(credentials.token())?;
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let user = web::block(move || User::get(&mut conn, claims.username))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?;
    Ok(HttpResponse::Ok().json(user))
}
