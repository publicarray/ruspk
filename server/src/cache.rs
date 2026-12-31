//! In-memory response cache with a time limit and a size limit.

use actix_web::web::Bytes;
use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};

/// Clients choose the `build` number in the key, so the total size is bounded.
const MAX_BYTES: usize = 128 * 1024 * 1024;

pub struct Cache {
    ttl: Duration,
    max_bytes: usize,
    state: RwLock<State>,
}

#[derive(Default)]
struct State {
    entries: HashMap<String, (Instant, Bytes)>,
    bytes: usize,
    generation: u64,
}

impl Cache {
    pub fn new(ttl: Duration) -> Self {
        Cache {
            ttl,
            max_bytes: MAX_BYTES,
            state: Default::default(),
        }
    }

    pub fn get(&self, key: &str) -> Option<Bytes> {
        let state = self.state.read().unwrap();
        let (inserted, body) = state.entries.get(key)?;
        (inserted.elapsed() < self.ttl).then(|| body.clone())
    }

    /// Take this before querying the database and hand it to [`Cache::insert`].
    pub fn generation(&self) -> u64 {
        self.state.read().unwrap().generation
    }

    /// Store a response unless the cache was cleared since `generation`, in
    /// which case the response may be based on outdated data.
    pub fn insert(&self, generation: u64, key: String, body: Bytes) {
        if self.ttl.is_zero() || body.len() > self.max_bytes {
            return;
        }
        let mut state = self.state.write().unwrap();
        if state.generation != generation {
            return;
        }
        if state.bytes + body.len() > self.max_bytes {
            let ttl = self.ttl;
            state.entries.retain(|_, (inserted, _)| inserted.elapsed() < ttl);
            state.bytes = state.entries.values().map(|(_, b)| b.len()).sum();
            if state.bytes + body.len() > self.max_bytes {
                state.entries.clear();
                state.bytes = 0;
            }
        }
        state.bytes += body.len();
        if let Some((_, old)) = state.entries.insert(key, (Instant::now(), body)) {
            state.bytes -= old.len();
        }
    }

    /// Forget everything; call after changing packages, versions or builds.
    pub fn clear(&self) {
        let mut state = self.state.write().unwrap();
        state.entries.clear();
        state.bytes = 0;
        state.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache(ttl: u64, max_bytes: usize) -> Cache {
        Cache {
            max_bytes,
            ..Cache::new(Duration::from_secs(ttl))
        }
    }

    #[test]
    fn stores_and_clears() {
        let c = cache(60, 100);
        c.insert(0, "a".into(), Bytes::from_static(b"1"));
        assert_eq!(c.get("a").unwrap(), "1");
        c.clear();
        assert!(c.get("a").is_none());
        c.insert(0, "a".into(), Bytes::from_static(b"stale"));
        assert!(c.get("a").is_none());
    }

    #[test]
    fn zero_ttl_disables_caching() {
        let c = cache(0, 100);
        c.insert(0, "a".into(), Bytes::from_static(b"1"));
        assert!(c.get("a").is_none());
    }

    #[test]
    fn stays_within_the_size_limit() {
        let c = cache(60, 10);
        for i in 0..50 {
            c.insert(0, i.to_string(), Bytes::from_static(b"1234"));
            c.insert(0, i.to_string(), Bytes::from_static(b"1234"));
        }
        let state = c.state.read().unwrap();
        assert!(state.bytes <= 10);
        assert_eq!(state.bytes, state.entries.len() * 4);
    }
}
