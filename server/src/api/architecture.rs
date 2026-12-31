use crate::AppData;
use crate::api::insert_error;
use crate::models::*;
use crate::utils;
use actix_web::{Error, HttpRequest, HttpResponse, delete, error, get, post, web};
use actix_web_grants::proc_macro::has_any_role;
use anyhow::Result;

/// retrieve all architectures
#[get("/architecture")]
pub async fn get_all(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    // pub async fn get_architectures(req: HttpRequest, json_data: web::Json<utils::Paginate>, data: web::Data<AppData>) -> Result<HttpResponse, Error>{
    // let (q_limit, q_offset) = utils::paginate_qs(req.query_string());
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    // let limit = json_data.size.unwrap_or(q_limit);
    // let offset = json_data.page.unwrap_or(q_offset);
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || DbArchitecture::find_all(&mut conn, limit, offset, q))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?;
    Ok(HttpResponse::Ok().json(response))
}

/// add an architecture
#[post("/architecture")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn post(architecture: web::Json<NewArchitecture>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    // the code becomes part of file names
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if !(1..=20).contains(&architecture.code.len()) || !architecture.code.chars().all(valid) {
        return Err(error::ErrorUnprocessableEntity(
            "The code needs 1 to 20 letters, digits, dashes or underscores.",
        ));
    }
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || DbArchitecture::create(&mut conn, architecture.code.clone()))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(insert_error)?;
    Ok(HttpResponse::Ok().json(response))
}

/// delete an architecture by id
#[delete("/architecture")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn delete(post_data: web::Json<utils::IdType>, app_data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let mut conn = app_data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || DbArchitecture::delete(&mut conn, post_data.id))
        .await
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?
        .map_err(|e| {
            debug!("{}", e);
            error::ErrorInternalServerError(e)
        })?;
    Ok(HttpResponse::Ok().json(response))
}
