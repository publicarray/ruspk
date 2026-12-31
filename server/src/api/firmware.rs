use crate::AppData;
use crate::api::insert_error;
use crate::models::*;
use crate::utils;
use actix_web::{Error, HttpRequest, HttpResponse, error, get, post, web};
use actix_web_grants::proc_macro::has_any_role;
use anyhow::Result;

/// retrieve all firmware
#[get("/firmware")]
pub async fn get_all(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || DbFirmware::find_all(&mut conn, limit, offset, q))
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

#[derive(Deserialize, Clone)]
pub struct CreateFirmware {
    version: String,
    build: i32,
    #[serde(rename = "type", default = "dsm")]
    firmware_type: String,
}
fn dsm() -> String {
    "dsm".to_string()
}

#[post("/firmware")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn post(post_data: web::Json<CreateFirmware>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let version = post_data.version.as_bytes();
    if !matches!(version, [major @ .., b'.', minor] if !major.is_empty() && major.iter().chain([minor]).all(u8::is_ascii_digit))
        || version.len() > 4
        || post_data.build < 1
    {
        return Err(error::ErrorUnprocessableEntity("The version has to look like 7.2."));
    }
    if !(3..=4).contains(&post_data.firmware_type.len())
        || !post_data.firmware_type.bytes().all(|c| c.is_ascii_lowercase())
    {
        return Err(error::ErrorUnprocessableEntity("Unknown type"));
    }
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || {
        DbFirmware::create(
            &mut conn,
            post_data.version.clone(),
            post_data.build,
            post_data.firmware_type.clone(),
        )
    })
    .await
    .map_err(|e| {
        debug!("{}", e);
        error::ErrorInternalServerError(e)
    })?
    .map_err(insert_error)?;
    Ok(HttpResponse::Ok().json(response))
}
