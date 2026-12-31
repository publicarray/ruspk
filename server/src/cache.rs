//! In-memory cache of compressed JSON responses with a time limit and a size limit.

use actix_web::http::header::{self, AcceptEncoding, ContentEncoding, Encoding};
use actix_web::web::Bytes;
use actix_web::{HttpMessage, HttpRequest, HttpResponse};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::sync::RwLock;
use std::time::{Duration, Instant};

/// Rough memory an entry needs besides its key and body
const OVERHEAD: usize = 200;

/// A JSON response, compressed if it is or could be in the cache
#[derive(Clone)]
pub enum Body {
    Plain(Bytes),
    Gzip(Bytes),
}

impl Body {
    fn gzip(plain: &[u8]) -> std::io::Result<Self> {
        let mut encoder = GzEncoder::new(Vec::with_capacity(plain.len() / 4), Compression::new(4));
        encoder.write_all(plain)?;
        Ok(Self::Gzip(encoder.finish()?.into()))
    }

    pub fn respond(self, req: &HttpRequest) -> HttpResponse {
        let mut response = HttpResponse::Ok();
        response.content_type("application/json");
        response.insert_header((header::VARY, "accept-encoding"));
        match self {
            Self::Plain(body) => response.body(body),
            Self::Gzip(body) if accepts_gzip(req) => response.insert_header(ContentEncoding::Gzip).body(body),
            Self::Gzip(body) => {
                let mut plain = Vec::with_capacity(body.len() * 6);
                match GzDecoder::new(&body[..]).read_to_end(&mut plain) {
                    Ok(_) => response.body(plain),
                    Err(e) => {
                        error!("Could not decompress a cached response: {e}");
                        HttpResponse::InternalServerError().finish()
                    }
                }
            }
        }
    }
}

fn accepts_gzip(req: &HttpRequest) -> bool {
    let available = [Encoding::gzip(), Encoding::identity()];
    req.get_header::<AcceptEncoding>()
        .is_some_and(|accepted| accepted.negotiate(available.iter()) == Some(Encoding::gzip()))
}

struct Entry {
    number: u64,
    inserted: Instant,
    size: usize,
    body: Body,
}

pub struct Cache {
    ttl: Duration,
    /// Clients choose the `build` number in the key, so the total size is bounded.
    max_bytes: usize,
    state: RwLock<State>,
}

#[derive(Default)]
struct State {
    entries: HashMap<String, Entry>,
    /// Key, number and time of insertion, oldest first. Replaced entries stay
    /// here until they would have expired.
    order: VecDeque<(String, u64, Instant)>,
    bytes: usize,
    inserted: u64,
    generation: u64,
}

impl State {
    fn remove_oldest(&mut self) {
        if let Some((key, number, _)) = self.order.pop_front()
            && self.entries.get(&key).is_some_and(|entry| entry.number == number)
            && let Some(entry) = self.entries.remove(&key)
        {
            self.bytes -= entry.size;
        }
    }
}

impl Cache {
    pub fn new(ttl: Duration, max_bytes: usize) -> Self {
        Cache {
            ttl,
            max_bytes,
            state: Default::default(),
        }
    }

    pub fn get(&self, key: &str) -> Option<Body> {
        let state = self.state.read().unwrap();
        let entry = state.entries.get(key)?;
        (entry.inserted.elapsed() < self.ttl).then(|| entry.body.clone())
    }

    /// Take this before querying the database and hand it to [`Cache::insert`].
    pub fn generation(&self) -> u64 {
        self.state.read().unwrap().generation
    }

    /// Compress a response and store it, unless the cache was cleared since
    /// `generation`, in which case it may be based on outdated data. The oldest
    /// entries make room for it. Takes milliseconds, so call it off the async threads.
    pub fn insert(&self, generation: u64, key: String, plain: Vec<u8>) -> std::io::Result<Body> {
        if self.ttl.is_zero() {
            return Ok(Body::Plain(plain.into()));
        }
        let body = Body::gzip(&plain)?;
        let (Body::Plain(data) | Body::Gzip(data)) = &body;
        let size = data.len() + 2 * key.len() + OVERHEAD;
        if size > self.max_bytes {
            return Ok(body);
        }
        let mut state = self.state.write().unwrap();
        if state.generation != generation {
            return Ok(body);
        }
        if let Some(old) = state.entries.remove(&key) {
            state.bytes -= old.size;
        }
        while state.bytes + size > self.max_bytes
            || state.order.front().is_some_and(|(_, _, at)| at.elapsed() >= self.ttl)
        {
            state.remove_oldest();
        }
        state.inserted += 1;
        state.bytes += size;
        let (number, inserted) = (state.inserted, Instant::now());
        state.order.push_back((key.clone(), number, inserted));
        let entry = Entry {
            number,
            inserted,
            size,
            body: body.clone(),
        };
        state.entries.insert(key, entry);
        Ok(body)
    }

    /// Forget everything; call after changing packages, versions or builds.
    pub fn clear(&self) {
        let mut state = self.state.write().unwrap();
        state.entries.clear();
        state.order.clear();
        state.bytes = 0;
        state.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::body::to_bytes;
    use actix_web::test::TestRequest;

    fn cache(ttl: Duration, max_bytes: usize) -> Cache {
        Cache::new(ttl, max_bytes)
    }
    const MINUTE: Duration = Duration::from_secs(60);

    fn insert(cache: &Cache, key: &str, text: &str) {
        cache
            .insert(cache.generation(), key.into(), text.as_bytes().to_vec())
            .unwrap();
    }

    fn check(cache: &Cache) {
        let state = cache.state.read().unwrap();
        assert!(state.bytes <= cache.max_bytes);
        assert_eq!(
            state.bytes,
            state.entries.values().map(|entry| entry.size).sum::<usize>()
        );
        assert!(state.order.len() >= state.entries.len());
    }

    #[test]
    fn stores_and_clears() {
        let c = cache(MINUTE, 10_000);
        insert(&c, "a", "1");
        assert!(c.get("a").is_some());
        c.clear();
        assert!(c.get("a").is_none());
        c.insert(0, "a".into(), b"stale".to_vec()).unwrap();
        assert!(c.get("a").is_none());
        check(&c);
    }

    #[test]
    fn zero_ttl_disables_caching() {
        let c = cache(Duration::ZERO, 10_000);
        assert!(matches!(
            c.insert(0, "a".into(), b"1".to_vec()).unwrap(),
            Body::Plain(_)
        ));
        assert!(c.get("a").is_none());
    }

    #[test]
    fn only_the_oldest_entries_make_room() {
        // room for a few entries
        let c = cache(MINUTE, 1_000);
        for i in 0..50 {
            insert(&c, &i.to_string(), "1234");
            insert(&c, &i.to_string(), "1234");
            check(&c);
        }
        let kept: Vec<i32> = (0..50).filter(|i| c.get(&i.to_string()).is_some()).collect();
        assert!(kept.len() >= 3, "{kept:?}");
        assert_eq!(kept, (50 - kept.len() as i32..50).collect::<Vec<_>>());
        insert(&c, &"long key".repeat(200), "1");
        assert!(c.get("49").is_some());
        check(&c);
    }

    #[test]
    fn expired_entries_are_removed() {
        let c = cache(Duration::from_millis(20), 10_000);
        insert(&c, "a", "1");
        insert(&c, "a", "2");
        std::thread::sleep(Duration::from_millis(30));
        assert!(c.get("a").is_none());
        insert(&c, "b", "1");
        check(&c);
        assert_eq!(c.state.read().unwrap().order.len(), 1);
    }

    #[actix_web::test]
    async fn compresses_only_for_clients_that_accept_it() {
        let c = cache(MINUTE, 10_000);
        insert(&c, "a", "[1]");
        for (accepted, compressed) in [
            (None, false),
            (Some("identity"), false),
            (Some("deflate, br"), false),
            (Some("gzip;q=0"), false),
            (Some("gzip"), true),
            (Some("gzip, deflate, br"), true),
        ] {
            let request = TestRequest::default();
            let request = match accepted {
                Some(value) => request.insert_header((header::ACCEPT_ENCODING, value)),
                None => request,
            };
            let response = c.get("a").unwrap().respond(&request.to_http_request());
            let encoding = response.headers().get(header::CONTENT_ENCODING).cloned();
            let body = to_bytes(response.into_body()).await.unwrap();
            assert_eq!(encoding.is_some(), compressed, "{accepted:?}");
            assert_eq!(body.starts_with(b"\x1f\x8b"), compressed, "{accepted:?}");
            assert_eq!(&body[..] == b"[1]", !compressed, "{accepted:?}");
        }
    }
}
