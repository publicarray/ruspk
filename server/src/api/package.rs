use crate::AppData;
use crate::DbId;
use crate::api::{insert_error, server_error};
use crate::builds::{self, Delete};
use crate::models::*;
use crate::utils;
use actix_web::{Error, HttpRequest, HttpResponse, delete, error, get, post, put, web};
use actix_web_grants::proc_macro::has_any_role;
use anyhow::Result;

#[derive(Deserialize)]
pub struct Filter {
    arch: Option<String>,
}

/// Packages, optionally only those for one architecture (`?arch=`)
#[get("/api/package")]
pub async fn get_all(
    req: HttpRequest,
    filter: web::Query<Filter>,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    let arch = filter.into_inner().arch.filter(|arch| !arch.is_empty());
    let arch = arch.map(|arch| crate::kernel::arch_from_syno(&arch).to_string());

    let key = format!("packages|{limit}|{offset}|{arch:?}|{q}");
    if let Some(body) = data.cache.get(&key) {
        return Ok(HttpResponse::Ok().content_type("application/json").body(body));
    }
    let shared = data.clone();
    let generation = data.cache.generation();
    let packages = web::block(move || {
        let conn = &mut *shared.pool.get()?;
        if let Some(arch) = &arch
            && !DbArchitecture::codes(conn)?.contains(arch)
        {
            return Ok(None);
        }
        anyhow::Ok(Some(DbPackage::find_all(conn, limit, offset, q, arch.as_deref())?))
    })
    .await?
    .map_err(server_error)?
    .ok_or_else(|| error::ErrorNotFound("unknown architecture"))?;
    let body = web::Bytes::from(serde_json::to_vec(&packages)?);
    data.cache.insert(generation, key, body.clone());
    Ok(HttpResponse::Ok().content_type("application/json").body(body))
}

/// A package with its screenshots, versions and builds
#[get("/api/package/{name}")]
pub async fn get(path: web::Path<String>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let package = web::block(move || DbPackage::find(&mut *data.pool.get()?, &path))
        .await?
        .map_err(server_error)?
        .ok_or_else(|| error::ErrorNotFound("package not found"))?;
    Ok(HttpResponse::Ok().json(package))
}

/// Codes of the architectures that packages can be filtered by
#[get("/api/architectures")]
pub async fn get_architectures(data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let codes = web::block(move || anyhow::Ok(DbArchitecture::codes(&mut *data.pool.get()?)?))
        .await?
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(codes))
}

/// All packages with their author and maintainers, also those without versions
#[get("/admin/package")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn get_managed(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    let packages = web::block(move || anyhow::Ok(ManagedPackage::find_all(&mut *data.pool.get()?, limit, offset, q)?))
        .await?
        .map_err(server_error)?;
    Ok(HttpResponse::Ok().json(packages))
}

#[derive(Deserialize)]
pub struct PostPackage {
    name: String,
    author_id: Option<DbId>,
    #[serde(default)]
    maintainers: Vec<DbId>,
}

/// create a new package
#[post("/package")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn post(body: web::Json<PostPackage>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    // the name becomes a directory
    if !crate::spk::is_valid_package_name(&body.name) {
        return Err(error::ErrorUnprocessableEntity("Invalid package name"));
    }
    let shared = data.clone();
    let package = web::block(move || {
        let conn = &mut *shared.pool.get()?;
        anyhow::Ok(DbPackage::create(conn, &body.name, body.author_id, &body.maintainers))
    })
    .await?
    .map_err(server_error)?
    .map_err(people_error)?;
    data.cache.clear();
    Ok(HttpResponse::Ok().json(package))
}

#[derive(Deserialize)]
pub struct PutPackage {
    id: DbId,
    author_id: Option<DbId>,
    maintainers: Vec<DbId>,
}

/// Set the author and maintainers of a package.
#[put("/package")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn put(body: web::Json<PutPackage>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let shared = data.clone();
    let package = web::block(move || {
        let conn = &mut *shared.pool.get()?;
        anyhow::Ok(DbPackage::set_people(conn, body.id, body.author_id, &body.maintainers))
    })
    .await?
    .map_err(server_error)?
    .map_err(people_error)?;
    data.cache.clear();
    Ok(HttpResponse::Ok().json(package))
}

fn people_error(e: diesel::result::Error) -> Error {
    use diesel::result::{DatabaseErrorKind::ForeignKeyViolation, Error::DatabaseError};
    match e {
        DatabaseError(ForeignKeyViolation, _) => error::ErrorUnprocessableEntity("Unknown user"),
        e => insert_error(e),
    }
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
