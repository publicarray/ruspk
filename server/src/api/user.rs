use crate::api::account::MAX_USERNAME;
use crate::api::{insert_error, server_error};
use crate::claims::decode_jwt;
use crate::models::*;
use crate::{AppData, DbConn, DbId, utils};
use actix_web::error::{ErrorConflict, ErrorNotFound, ErrorUnprocessableEntity};
use actix_web::{Error, HttpRequest, HttpResponse, delete, get, post, put, web};
use actix_web_grants::proc_macro::has_any_role;
use actix_web_httpauth::extractors::bearer::BearerAuth;

/// retrieve all users
#[get("/user")]
#[has_any_role("ADMIN")]
pub async fn get_all(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    let users = web::block(move || anyhow::Ok(User::find_all(&mut *data.pool.get()?, limit, offset, q)?))
        .await?
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(users))
}

/// Names of all users, to choose authors and maintainers from
#[get("/username")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn get_names(data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let names = web::block(move || anyhow::Ok(User::names(&mut *data.pool.get()?)?))
        .await?
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(names))
}

#[get("/role")]
#[has_any_role("ADMIN")]
pub async fn get_roles(data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let roles = web::block(move || anyhow::Ok(DbRole::find_all(&mut *data.pool.get()?)?))
        .await?
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(roles))
}

/// Change users. Names and roles of users are part of cached responses.
async fn change<T: Send + 'static>(
    data: web::Data<AppData>,
    action: impl FnOnce(&mut DbConn) -> Result<T, ChangeError> + Send + 'static,
) -> Result<T, Error> {
    let shared = data.clone();
    let result = web::block(move || anyhow::Ok(action(&mut shared.pool.get()?)))
        .await?
        .map_err(server_error)?;
    data.cache.clear();
    result.map_err(|e| match e {
        ChangeError::Refused(reason) => ErrorConflict(reason),
        ChangeError::Db(e) => insert_error(e),
    })
}

#[derive(Deserialize)]
pub struct PutUser {
    id: DbId,
    username: String,
    roles: Vec<String>,
    active: bool,
}

/// Set the username, roles and state of a user.
#[put("/user")]
#[has_any_role("ADMIN")]
pub async fn put(body: web::Json<PutUser>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let PutUser {
        id,
        username,
        mut roles,
        active,
    } = body.into_inner();
    let username = username.trim().to_string();
    if username.is_empty() || username.chars().count() > MAX_USERNAME {
        return Err(ErrorUnprocessableEntity("Invalid username"));
    }
    roles.sort();
    roles.dedup();
    change(data, move |conn| User::update(conn, id, &username, &roles, active)).await?;
    Ok(HttpResponse::Ok().json(1))
}

#[derive(Deserialize)]
pub struct Ids {
    ids: Vec<DbId>,
}

#[post("/user/action/{action}")]
#[has_any_role("ADMIN")]
pub async fn set_active(
    action: web::Path<String>,
    body: web::Json<Ids>,
    data: web::Data<AppData>,
    credentials: BearerAuth,
) -> Result<HttpResponse, Error> {
    if action.as_str() == "disable_two_factor" {
        return disable_two_factor(body.into_inner().ids, data, credentials).await;
    }
    let active = match action.as_str() {
        "activate" => true,
        "deactivate" => false,
        _ => return Err(ErrorNotFound("unknown action")),
    };
    let rows = change(data, move |conn| User::set_active(conn, &body.ids, active)).await?;
    Ok(HttpResponse::Ok().json(rows))
}

/// For users who lost their phone and their recovery codes.
async fn disable_two_factor(
    ids: Vec<DbId>,
    data: web::Data<AppData>,
    credentials: BearerAuth,
) -> Result<HttpResponse, Error> {
    let username = decode_jwt(credentials.token())?.username;
    let rows = change(data, move |conn| {
        // otherwise a session that somebody left open would be enough
        if Account::by_username(conn, &username)?.is_some_and(|me| ids.contains(&me.id)) {
            return Err(ChangeError::Refused("Turn it off for yourself under Profile".into()));
        }
        Ok(Account::disable_two_factor(conn, &ids)?)
    })
    .await?;
    Ok(HttpResponse::Ok().json(rows))
}

#[delete("/user")]
#[has_any_role("ADMIN")]
pub async fn delete(body: web::Json<utils::IdType>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = change(data, move |conn| User::delete(conn, body.id)).await?;
    Ok(HttpResponse::Ok().json(rows))
}

#[delete("/user/{id}")]
#[has_any_role("ADMIN")]
pub async fn delete_id(id: web::Path<DbId>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = change(data, move |conn| User::delete(conn, *id)).await?;
    Ok(HttpResponse::Ok().json(rows))
}
