use crate::api::server_error;
use crate::models::*;
use crate::utils;
use crate::{AppData, DbId};
use actix_web::{Error, HttpRequest, HttpResponse, delete, error, get, web};
use actix_web_grants::proc_macro::has_any_role;
use anyhow::Result;

/// retrieve all screenshots
#[get("/screenshot")]
pub async fn get_all(req: HttpRequest, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let (limit, offset, q) = utils::handle_query_parameters(req.query_string());
    let mut conn = data.pool.get().expect("couldn't get db connection from pool");
    let response = web::block(move || DbScreenshot::find_all(&mut conn, limit, offset, q))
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

/// Largest accepted screenshot
pub const MAX_SIZE: usize = 10 << 20;

#[derive(Deserialize)]
pub struct Upload {
    package: String,
    filename: String,
}

/// The file extension, if it is allowed and the content is of that type.
fn image_extension(filename: &str, content: &[u8]) -> Option<String> {
    let extension = filename.rsplit_once('.')?.1.to_lowercase();
    let matches = match extension.as_str() {
        "png" => content.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => content.starts_with(b"\xff\xd8\xff"),
        "gif" => content.starts_with(b"GIF8"),
        "webp" => content.starts_with(b"RIFF") && content.get(8..12) == Some(b"WEBP"),
        _ => false,
    };
    matches.then_some(extension)
}

/// Add a screenshot. The body is the image, its name and package are parameters.
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn post(
    query: web::Query<Upload>,
    body: web::Bytes,
    data: web::Data<AppData>,
) -> Result<HttpResponse, Error> {
    let extension = image_extension(&query.filename, &body)
        .ok_or_else(|| error::ErrorUnprocessableEntity("Not a PNG, JPEG, GIF or WebP image"))?;
    let shared = data.clone();
    let created = web::block(move || DbScreenshot::create(&mut *shared.pool.get()?, &query.package, &extension, &body))
        .await?
        .map_err(server_error)?
        .ok_or_else(|| error::ErrorUnprocessableEntity("Unknown package"))?;
    data.cache.clear();
    Ok(HttpResponse::Created().json(created))
}

async fn remove(id: DbId, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    let shared = data.clone();
    let rows = web::block(move || anyhow::Ok(DbScreenshot::delete(&mut *shared.pool.get()?, id)?))
        .await?
        .map_err(server_error)?;
    data.cache.clear();
    Ok(HttpResponse::Ok().json(rows))
}

#[delete("/screenshot")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn delete(body: web::Json<utils::IdType>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    remove(body.id, data).await
}

#[delete("/screenshot/{id}")]
#[has_any_role("ADMIN", "PACKAGE_ADMIN")]
pub async fn delete_id(id: web::Path<DbId>, data: web::Data<AppData>) -> Result<HttpResponse, Error> {
    remove(*id, data).await
}

#[cfg(test)]
mod tests {
    use super::image_extension;

    #[test]
    fn only_images_are_accepted() {
        assert_eq!(image_extension("A.PNG", b"\x89PNG\r\n\x1a\n..."), Some("png".into()));
        assert_eq!(image_extension("a.webp", b"RIFF1234WEBP"), Some("webp".into()));
        for (name, content) in [
            ("a.png", &b"<html>"[..]),
            ("a.svg", b"<svg>"),
            ("a.html", b"GIF89a"),
            ("png", b"\x89PNG\r\n\x1a\n"),
            ("a.jpg", b""),
        ] {
            assert_eq!(image_extension(name, content), None, "{name}");
        }
    }
}
