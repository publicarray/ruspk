use crate::AppData;
use crate::api::server_error;
use crate::builds::{self, Delete};
use crate::models::*;
use crate::utils;
use actix_web::{Error, HttpRequest, HttpResponse, delete, error, get, web};
use actix_web_grants::proc_macro::has_any_role;
use anyhow::Result;

/// retrieve all versions
#[get("/api/version")]
pub async fn get_all(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || DbVersion::find_all(&mut conn, limit, offset, q))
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

#[delete("/version")]
#[has_any_role("ADMIN")]
pub async fn delete(body: web::Json<utils::IdType>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = builds::delete(data, Delete::Version(body.id))
        .await
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(rows))
}

#[delete("/version/{id}")]
#[has_any_role("ADMIN")]
pub async fn delete_id(id: web::Path<i32>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = builds::delete(data, Delete::Version(*id)).await.map_err(server_error)?;
    Ok(HttpResponse::Ok().json(rows))
}
