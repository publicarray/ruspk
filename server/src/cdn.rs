//! Tell the CDN (Fastly) to drop files that moved or were deleted, as spkrepo does.

use crate::catalog::file_path;
use std::time::Duration;

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Purge files in the background. It is optional, so failures are only logged.
pub fn purge(paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    let (Some(token), Some(host)) = (var("CDN_PURGE_TOKEN"), var("PACKAGES_CDN_HOST")) else {
        info!("CDN purge skipped (not configured): {}", paths.join(", "));
        return;
    };
    actix_web::rt::spawn(async move {
        let client = awc::Client::builder()
            .connector(awc::Connector::new().rustls(std::sync::Arc::new(crate::utils::rustls_client_config())))
            .timeout(Duration::from_secs(10))
            .finish();
        let method = awc::http::Method::from_bytes(b"PURGE").expect("valid method");
        for url in paths.iter().flat_map(|path| urls(&host, path)) {
            match client
                .request(method.clone(), &url)
                .insert_header(("Fastly-Key", token.as_str()))
                .send()
                .await
            {
                Ok(response) if response.status().is_success() => info!("CDN purge issued: {url}"),
                Ok(response) => warn!("CDN purge failed for {url}: {}", response.status()),
                Err(e) => warn!("CDN purge failed for {url}: {e}"),
            }
        }
    });
}

/// The CDN keeps a file under the address it was requested with. Names contain
/// brackets, which are escaped in our links but not in those of every client.
fn urls(host: &str, path: &str) -> Vec<String> {
    let base = if host.contains("://") {
        host.trim_end_matches('/').to_string()
    } else {
        format!("https://{host}")
    };
    let path = path.trim_start_matches('/');
    let mut urls = vec![format!("{base}/{}", file_path(path))];
    let plain = format!("{base}/{path}");
    if plain != urls[0] {
        urls.push(plain);
    }
    urls
}

#[cfg(test)]
mod tests {
    use super::urls;

    #[test]
    fn purges_every_spelling() {
        assert_eq!(
            urls("cdn.example.com", "/a/1/a.v1.f1[x86].spk"),
            [
                "https://cdn.example.com/a/1/a.v1.f1%5Bx86%5D.spk",
                "https://cdn.example.com/a/1/a.v1.f1[x86].spk"
            ]
        );
        assert_eq!(urls("http://localhost:1/", "a.spk"), ["http://localhost:1/a.spk"]);
    }
}
