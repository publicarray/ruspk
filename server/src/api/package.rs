use crate::AppData;
use crate::DbId;
use crate::api::{insert_error, server_error};
use crate::builds::{self, Delete};
use crate::models::*;
use crate::utils;
use actix_web::{Error, HttpRequest, HttpResponse, delete, error, get, post, web};
use actix_web_grants::proc_macro::has_any_role;
use anyhow::Result;

/// retrieve all packages
#[get("/api/package")]
pub async fn get_all(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());

    let key = format!("packages|{limit}|{offset}|{q}");
    if let Some(body) = data.cache.get(&key) {
        return Ok(HttpResponse::Ok().content_type("application/json").body(body));
    }
    let shared = data.clone();
    let generation = data.cache.generation();
    let packages = web::block(move || anyhow::Ok(DbPackage::find_all(&mut *shared.pool.get()?, limit, offset, q)?))
        .await?
        .map_err(server_error)?;
    let body = web::Bytes::from(serde_json::to_vec(&packages)?);
    data.cache.insert(generation, key, body.clone());
    Ok(HttpResponse::Ok().content_type("application/json").body(body))
}

/// get package by slug
#[get("/api/package/{name}")]
pub async fn get(path: web::Path<String>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let package = web::block(move || anyhow::Ok(DbPackage::find(&mut *data.pool.get()?, path.into_inner())?))
        .await?
        .map_err(server_error)?
        .ok_or_else(|| error::ErrorNotFound("package not found"))?;
    Ok(HttpResponse::Ok().json(package))
}

#[derive(Deserialize, Clone)]
pub struct PostPackage {
    name: String,
    author_id: Option<DbId>,
}

/// create a new package
#[post("/package")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn post(post_data: web::Json<PostPackage>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    // the name becomes a directory
    if !crate::spk::is_valid_package_name(&post_data.name) {
        return Err(error::ErrorUnprocessableEntity("Invalid package name"));
    }
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response =
        web::block(move || DbPackage::create_package(&mut conn, post_data.author_id, post_data.name.clone()))
            .await
            .map_err(|e| {
                debug!("{}", e);
                error::ErrorInternalServerError(e)
            })?
            .map_err(insert_error)?;
    Ok(HttpResponse::Ok().json(response))
}

#[delete("/package")]
#[has_any_role("ADMIN")]
pub async fn delete(body: web::Json<utils::IdType>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = builds::delete(data, Delete::Package(body.id))
        .await
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(rows))
}

#[delete("/package/{id}")]
#[has_any_role("ADMIN")]
pub async fn delete_id(id: web::Path<i32>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let rows = builds::delete(data, Delete::Package(*id)).await.map_err(server_error)?;
    Ok(HttpResponse::Ok().json(rows))
}
