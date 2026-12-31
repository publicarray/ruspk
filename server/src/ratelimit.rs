//! Requests per client address, for endpoints that send mail or check passwords.

use actix_web::HttpRequest;
use lazy_static::lazy_static;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

lazy_static! {
    /// Header with the address of the client, set by a trusted proxy
    static ref CLIENT_IP_HEADER: Option<String> =
        std::env::var("CLIENT_IP_HEADER").ok().filter(|name| !name.is_empty());
}

/// Entries to keep before looking for expired ones
const MAX_ENTRIES: usize = 10_000;

pub struct Limit {
    pub name: &'static str,
    pub requests: u32,
    pub window: Duration,
}

const HOUR: Duration = Duration::from_secs(3600);
// the limits of spkrepo
pub const LOGIN: Limit = Limit {
    name: "login",
    requests: 20,
    window: Duration::from_secs(60),
};
pub const REGISTER: Limit = Limit {
    name: "register",
    requests: 10,
    window: HOUR,
};
pub const RESET: Limit = Limit {
    name: "reset",
    requests: 10,
    window: HOUR,
};
pub const CONFIRM: Limit = Limit {
    name: "confirm",
    requests: 10,
    window: HOUR,
};

/// Codes for two-factor login, per account. A guess is right about once in 333,000 times
pub const CODE: Limit = Limit {
    name: "code",
    requests: 10,
    window: HOUR,
};

/// End of the window and requests in it, by limit and client
type Entries = HashMap<(&'static str, String), (Instant, u32)>;

#[derive(Default)]
pub struct RateLimiter(Mutex<Entries>);

impl RateLimiter {
    pub fn allow(&self, limit: &Limit, client: String) -> bool {
        self.allow_at(limit, client, Instant::now())
    }

    /// Start again, after a success
    pub fn forget(&self, limit: &Limit, client: String) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(limit.name, client));
    }

    fn allow_at(&self, limit: &Limit, client: String, now: Instant) -> bool {
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= MAX_ENTRIES {
            entries.retain(|_, (end, _)| *end > now);
        }
        let entry = entries.entry((limit.name, client)).or_insert((now + limit.window, 0));
        if entry.0 <= now {
            *entry = (now + limit.window, 0);
        }
        entry.1 = entry.1.saturating_add(1);
        entry.1 <= limit.requests
    }
}

/// The address of the client. Proxy headers are easy to forge, so only the
/// configured one is used.
pub fn address(req: &HttpRequest) -> Option<IpAddr> {
    let forwarded = CLIENT_IP_HEADER.as_ref().and_then(|name| {
        let value = req.headers().get_all(name.as_str()).last()?.to_str().ok()?;
        value.rsplit(',').next()?.trim().parse().ok()
    });
    forwarded.or_else(|| req.peer_addr().map(|addr| addr.ip()))
}

/// What to count requests for
pub fn client(req: &HttpRequest) -> String {
    address(req).map(group).unwrap_or_default()
}

/// One customer usually has a whole IPv6 /64
fn group(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => format!("{:x?}", &ip.segments()[..4]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_each_client_and_starts_again() {
        let limiter = RateLimiter::default();
        let now = Instant::now();
        let allow = |client: &str, now| limiter.allow_at(&RESET, client.to_string(), now);
        assert!((0..10).all(|_| allow("a", now)));
        assert!(!allow("a", now));
        assert!(allow("b", now));
        assert!(limiter.allow_at(&CONFIRM, "a".to_string(), now));
        assert!(allow("a", now + HOUR));
        assert!((0..20).any(|_| !allow("a", now + HOUR)));
        limiter.forget(&RESET, "a".to_string());
        assert!(allow("a", now + HOUR));
    }

    #[test]
    fn groups_ipv6_networks() {
        let group = |ip: &str| group(ip.parse().unwrap());
        assert_eq!(group("2001:db8::1"), group("2001:db8::ffff:1"));
        assert_ne!(group("2001:db8::1"), group("2001:db8:0:1::1"));
        assert_eq!(group("::ffff:192.0.2.1"), "192.0.2.1");
    }
}
