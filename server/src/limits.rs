//! Slows down who tries many passwords or creates many accounts. Kept in memory, so no address is stored.
use crate::{Answer, App, Failure};
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::request::Parts,
};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Mutex,
    time::{Duration, Instant},
};

pub struct Limits {
    /// Tries by key, and when the count starts again.
    counts: Mutex<HashMap<String, (u32, Instant)>>,
    /// The address of the visitor comes from the proxy.
    proxied: bool,
}
impl Limits {
    pub fn new(proxied: bool) -> Self {
        Limits { counts: Mutex::default(), proxied }
    }
    /// Counts one more try. Returns `false` above `max` tries in `seconds`.
    pub fn allow(&self, key: String, max: u32, seconds: u64) -> bool {
        let mut counts = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let fresh = (0, now + Duration::from_secs(seconds));
        let x = counts.entry(key).or_insert(fresh);
        if x.1 <= now {
            *x = fresh;
        }
        x.0 += 1;
        x.0 <= max
    }
    /// Whether `max` tries were already counted. Counts nothing.
    pub fn is_reached(&self, key: &str, max: u32) -> bool {
        let counts = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        counts.get(key).is_some_and(|x| x.1 > Instant::now() && x.0 >= max)
    }
    pub fn forget_old(&self) {
        let now = Instant::now();
        self.counts.lock().unwrap_or_else(|e| e.into_inner()).retain(|_, x| x.1 > now);
    }
}

/// Where a request comes from, as one key.
pub struct Visitor(pub String);
impl FromRequestParts<App> for Visitor {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Answer<Self> {
        let header = parts.headers.get("x-forwarded-for").and_then(|v| v.to_str().ok());
        // The proxy adds the real address at the end.
        let given = header.filter(|_| app.limits.proxied).and_then(|v| v.rsplit(',').next()?.trim().parse().ok());
        let direct = || parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        Ok(Visitor(match given.or_else(direct) {
            // A home has a whole range of these.
            Some(IpAddr::V6(ip)) => format!("{:x?}", &ip.segments()[..4]),
            Some(ip) => ip.to_string(),
            None => String::new(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_tries() {
        let l = Limits::new(false);
        assert!((0..3).all(|_| l.allow("a".into(), 3, 60)));
        assert!(!l.allow("a".into(), 3, 60) && l.allow("b".into(), 3, 60));
        assert!(l.is_reached("a", 3) && !l.is_reached("a", 5) && !l.is_reached("none", 1));
        assert!(l.allow("c".into(), 1, 0) && l.allow("c".into(), 1, 0));
        l.forget_old();
        assert_eq!(l.counts.lock().unwrap().len(), 2);
    }
}
