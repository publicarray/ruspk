//! Serves the web UI, a single-page application built by Vite.

use crate::headers::ui_policy;
use actix_files::NamedFile;
use actix_web::dev::{ServiceRequest, ServiceResponse};
use actix_web::http::header::{ACCEPT, CACHE_CONTROL, CONTENT_SECURITY_POLICY, HeaderValue};
use actix_web::http::{Method, StatusCode};
use actix_web::{Error, HttpRequest, HttpResponse};
use lazy_static::lazy_static;
use std::path::{Component, Path, PathBuf};

lazy_static! {
    #[derive(Copy, Clone, Debug)]
    pub static ref UI_PATH: String = std::env::var("UI_PATH").unwrap_or_else(|_| "frontend/dist".to_string());
}

/// First path segments of the pages in `frontend/src/main.jsx`
const PAGES: [&str; 8] = [
    "admin", "confirm", "login", "logout", "package", "packages", "register", "reset",
];

/// A browser that opens the site. Devices ask "/" for packages, always with parameters.
pub fn is_home(method: &Method, query: &str) -> bool {
    matches!(*method, Method::GET | Method::HEAD) && query.is_empty() && index().is_file()
}

fn index() -> PathBuf {
    Path::new(&*UI_PATH).join("index.html")
}

fn asset(path: &str) -> Option<PathBuf> {
    let relative = Path::new(path.trim_start_matches('/'));
    let safe = relative.components().all(|c| matches!(c, Component::Normal(_)));
    let file = Path::new(&*UI_PATH).join(relative);
    (safe && relative != Path::new("") && file.is_file()).then_some(file)
}

/// The start page, for requests that match `is_home`
pub async fn home(req: HttpRequest) -> Result<HttpResponse, Error> {
    let mut response = NamedFile::open_async(index()).await?.into_response(&req);
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(CONTENT_SECURITY_POLICY, ui_policy());
    Ok(response)
}

/// Everything no other route or repository file answered.
pub async fn serve(req: ServiceRequest) -> Result<ServiceResponse, Error> {
    let (req, _) = req.into_parts();
    let not_found = || HttpResponse::NotFound().finish();
    if !matches!(*req.method(), Method::GET | Method::HEAD) {
        return Ok(ServiceResponse::new(req, not_found()));
    }
    let path = req.path().to_string();
    let (file, cache, status) = if let Some(file) = asset(&path) {
        // names of built assets contain a hash of the content
        let cache = if path.starts_with("/assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "public, max-age=3600"
        };
        (file, cache, StatusCode::OK)
    } else {
        let known = PAGES.contains(&path.split('/').nth(1).unwrap_or_default());
        let browser = req
            .headers()
            .get(ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("text/html"));
        if !(known || browser) || !index().is_file() {
            return Ok(ServiceResponse::new(req, not_found()));
        }
        // the UI shows its own page for unknown addresses
        let status = if known { StatusCode::OK } else { StatusCode::NOT_FOUND };
        (index(), "no-cache", status)
    };
    let mut response = NamedFile::open_async(file).await?.into_response(&req);
    if status == StatusCode::NOT_FOUND {
        *response.status_mut() = status;
    }
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(CONTENT_SECURITY_POLICY, ui_policy());
    Ok(ServiceResponse::new(req, response))
}
