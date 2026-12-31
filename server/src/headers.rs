//! Tell browsers and the CDN what they may keep and what pages may load.
//!
//! Fastly keeps responses by address alone, no matter who is logged in, unless
//! they say otherwise. Everything that is not known to be public is private.

use actix_web::dev::ServiceResponse;
use actix_web::http::header::{self, HeaderMap, HeaderName, HeaderValue};
use actix_web::http::{Method, StatusCode};
use lazy_static::lazy_static;

const PUBLIC: &str = "public";
const PRIVATE: &str = "no-store, private";

/// The web UI: own scripts and styles, images of packages from the CDN, Turnstile to register
const UI_POLICY: &str = "default-src 'none'; script-src 'self' https://challenges.cloudflare.com; \
    style-src 'self'; img-src 'self' data: https:; connect-src 'self'; \
    frame-src https://challenges.cloudflare.com; base-uri 'none'; form-action 'self'; frame-ancestors 'self'";
/// Everything else is data, also when it is opened as a page
const DATA_POLICY: &str = "default-src 'none'; frame-ancestors 'self'";

lazy_static! {
    /// `CONTENT_SECURITY_POLICY` replaces the policy of the UI
    static ref UI_POLICY_VALUE: HeaderValue = std::env::var("CONTENT_SECURITY_POLICY")
        .ok()
        .filter(|policy| !policy.is_empty())
        .map(|policy| HeaderValue::from_str(&policy).expect("invalid CONTENT_SECURITY_POLICY"))
        .unwrap_or(HeaderValue::from_static(UI_POLICY));
}

/// For pages of the web UI
pub fn ui_policy() -> HeaderValue {
    UI_POLICY_VALUE.clone()
}

fn cache_control(method: &Method, path: &str, authorized: bool, status: StatusCode) -> &'static str {
    let public = match *method {
        Method::GET | Method::HEAD => {
            // the same for everyone, also with a token
            matches!(path, "/api/package" | "/api/architectures")
                || path.starts_with("/api/package/")
                // package lists, files of the repository, the web UI
                || !(authorized || path == "/api" || path.starts_with("/api/"))
        }
        // older devices ask for package lists with POST, which Fastly keeps as well
        Method::POST => matches!(path, "/" | "/nas"),
        _ => false,
    };
    if public && !status.is_server_error() {
        PUBLIC
    } else {
        PRIVATE
    }
}

/// Add the headers of spkrepo and a content security policy, but keep what a handler has set.
pub fn add<B>(response: &mut ServiceResponse<B>) {
    let request = response.request();
    let cache = cache_control(
        request.method(),
        request.path(),
        request.headers().contains_key(header::AUTHORIZATION),
        response.status(),
    );
    let secure = request.connection_info().scheme() == "https";
    let headers = response.headers_mut();
    set_default(headers, header::CACHE_CONTROL, cache);
    set_default(headers, header::CONTENT_SECURITY_POLICY, DATA_POLICY);
    set_default(headers, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set_default(headers, header::X_FRAME_OPTIONS, "SAMEORIGIN");
    set_default(headers, header::REFERRER_POLICY, "strict-origin-when-cross-origin");
    set_default(
        headers,
        HeaderName::from_static("permissions-policy"),
        "geolocation=(), microphone=(), camera=()",
    );
    // not in spkrepo: other sites that open ruspk get no access to its window
    set_default(
        headers,
        HeaderName::from_static("cross-origin-opener-policy"),
        "same-origin",
    );
    if secure {
        set_default(
            headers,
            header::STRICT_TRANSPORT_SECURITY,
            "max-age=31536000; includeSubDomains",
        );
    }
}

fn set_default(headers: &mut HeaderMap, name: HeaderName, value: &'static str) {
    if !headers.contains_key(&name) {
        headers.insert(name, HeaderValue::from_static(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_responses_are_public() {
        let get = |path| cache_control(&Method::GET, path, false, StatusCode::OK);
        for path in [
            "/",
            "/nas",
            "/nas/git/1/a.spk",
            "/git/1/icon.png",
            "/api/package",
            "/api/package/git",
            "/api/architectures",
        ] {
            assert_eq!(get(path), PUBLIC, "{path}");
        }
        for path in [
            "/api",
            "/api/profile",
            "/api/admin/user",
            "/api/user",
            "/api/settings",
            "/api/packages",
            "/api/new",
        ] {
            assert_eq!(get(path), PRIVATE, "{path}");
        }
        let post = |path| cache_control(&Method::POST, path, false, StatusCode::OK);
        assert_eq!(post("/"), PUBLIC);
        assert_eq!(post("/nas"), PUBLIC);
        for path in ["/login", "/api/package", "/api/packages", "/packages", "/reset"] {
            assert_eq!(post(path), PRIVATE, "{path}");
        }
        assert_eq!(
            cache_control(&Method::DELETE, "/api/package/1", true, StatusCode::OK),
            PRIVATE
        );
        // devices that ask for something wrong would ask again
        assert_eq!(
            cache_control(&Method::GET, "/nas", false, StatusCode::BAD_REQUEST),
            PUBLIC
        );
        assert_eq!(
            cache_control(&Method::GET, "/nas", false, StatusCode::INTERNAL_SERVER_ERROR),
            PRIVATE
        );
        // another spelling of an address of the API
        assert_eq!(
            cache_control(&Method::GET, "/%61pi/profile", true, StatusCode::OK),
            PRIVATE
        );
    }
}
