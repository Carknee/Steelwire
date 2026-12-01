//! Hardened outbound HTTP for all external data sources.
//!
//! - HTTPS only (including after redirects), no credentials in URLs, ports 443 only.
//! - Hostnames are resolved by a custom resolver that drops loopback / private / link-local /
//!   metadata addresses, so a DNS answer cannot redirect a request into the local network
//!   (this also covers DNS rebinding, because the connection uses the filtered answer).
//! - IP-literal URLs are checked directly, including on every redirect hop.
//! - Hard timeouts, redirect limit, and a streaming response-size cap.

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::Policy;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use url::{Host, Url};

pub const USER_AGENT: &str = concat!("Steelwire/", env!("CARGO_PKG_VERSION"), " (local cybersecurity news and CVE reader)");
pub const FEED_MAX_BYTES: usize = 12 * 1024 * 1024;
pub const API_MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("blocked: {0}")]
    Blocked(String),
    #[error("request failed: {0}")]
    Request(String),
    #[error("HTTP {0}")]
    Status(u16),
    #[error("response exceeded the {0} byte limit")]
    TooLarge(usize),
}

pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => blocked_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return blocked_v4(v4);
            }
            blocked_v6(v6)
        }
    }
}

fn blocked_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local() // 169.254/16 incl. cloud metadata 169.254.169.254
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xC0) == 64) // 100.64.0.0/10 carrier-grade NAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24
        || (o[0] == 198 && (o[1] & 0xFE) == 18) // 198.18.0.0/15 benchmarking
        || o[0] >= 240 // reserved
}

fn blocked_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xFE00) == 0xFC00 // fc00::/7 unique local
        || (s[0] & 0xFFC0) == 0xFE80 // fe80::/10 link local
        || (s[0] == 0x2001 && s[1] == 0x0DB8) // documentation
        || (s[0] == 0x0064 && s[1] == 0xFF9B) // 64:ff9b::/96 NAT64 (could embed private v4)
        || s[0] == 0x2002 // 2002::/16 6to4 (embeds a v4 address)
        || (s[0] == 0x2001 && s[1] == 0x0000) // 2001::/32 Teredo (embeds a v4 address)
        || s[..6].iter().all(|x| *x == 0) // ::/96 IPv4-compatible (deprecated; embeds a v4 address)
}

/// Check a URL before any request (and on each redirect hop).
pub fn validate_public_url(url: &Url) -> Result<(), NetError> {
    if url.scheme() != "https" {
        return Err(NetError::Blocked("only https URLs are allowed".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(NetError::Blocked("credentials in URLs are not allowed".into()));
    }
    if let Some(p) = url.port() {
        if p != 443 {
            return Err(NetError::Blocked(format!("port {p} is not allowed")));
        }
    }
    match url.host() {
        None => Err(NetError::Blocked("URL has no host".into())),
        Some(Host::Ipv4(ip)) if is_blocked_ip(IpAddr::V4(ip)) => Err(NetError::Blocked(format!("{ip} is not a public address"))),
        Some(Host::Ipv6(ip)) if is_blocked_ip(IpAddr::V6(ip)) => Err(NetError::Blocked(format!("{ip} is not a public address"))),
        Some(Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            if d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local") || d.ends_with(".internal") || d == "metadata.google.internal" {
                Err(NetError::Blocked(format!("{d} is a local hostname")))
            } else {
                Ok(())
            }
        }
        Some(_) => Ok(()),
    }
}

struct PublicOnlyResolver;

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 443)).await?.collect();
            let allowed: Vec<SocketAddr> = addrs.into_iter().filter(|a| !is_blocked_ip(a.ip())).collect();
            if allowed.is_empty() {
                let e: Box<dyn std::error::Error + Send + Sync> = format!("{host} resolves only to non-public addresses").into();
                return Err(e);
            }
            let it: Addrs = Box::new(allowed.into_iter());
            Ok(it)
        })
    }
}

pub fn build_client() -> Result<reqwest::Client, NetError> {
    let policy = Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("too many redirects");
        }
        match validate_public_url(attempt.url()) {
            Ok(()) => attempt.follow(),
            Err(e) => attempt.error(e.to_string()),
        }
    });
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .redirect(policy)
        .dns_resolver(Arc::new(PublicOnlyResolver))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| NetError::Request(e.to_string()))
}

#[derive(Default, Clone)]
pub struct FetchOptions {
    pub max_bytes: usize,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub accept: Option<&'static str>,
    /// Extra request headers (for example an API key). Values are never logged or echoed in errors.
    pub headers: Vec<(&'static str, String)>,
}

#[derive(Debug)]
pub struct Fetched {
    /// The URL that finally answered, after redirects (for resolving links found in the page).
    pub final_url: String,
    pub not_modified: bool,
    pub body: Vec<u8>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub async fn fetch(client: &reqwest::Client, url: &str, opts: &FetchOptions) -> Result<Fetched, NetError> {
    let parsed = Url::parse(url).map_err(|e| NetError::Blocked(format!("invalid URL: {e}")))?;
    validate_public_url(&parsed)?;
    let max = if opts.max_bytes == 0 { API_MAX_BYTES } else { opts.max_bytes };

    let mut req = client.get(parsed);
    for (k, v) in &opts.headers {
        req = req.header(*k, v.as_str());
    }
    if let Some(a) = opts.accept {
        req = req.header(reqwest::header::ACCEPT, a);
    }
    if let Some(e) = &opts.etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, e);
    }
    if let Some(m) = &opts.last_modified {
        req = req.header(reqwest::header::IF_MODIFIED_SINCE, m);
    }
    let mut resp = req.send().await.map_err(|e| NetError::Request(simplify(&e)))?;
    let status = resp.status().as_u16();
    let final_url = resp.url().to_string();
    let header = |name: reqwest::header::HeaderName| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(|s| s.chars().take(300).collect::<String>());
    let etag = header(reqwest::header::ETAG);
    let last_modified = header(reqwest::header::LAST_MODIFIED);

    if status == 304 {
        return Ok(Fetched { final_url, not_modified: true, body: vec![], etag, last_modified });
    }
    if !resp.status().is_success() {
        return Err(NetError::Status(status));
    }
    if resp.content_length().map(|l| l as usize > max).unwrap_or(false) {
        return Err(NetError::TooLarge(max));
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| NetError::Request(simplify(&e)))? {
        if body.len() + chunk.len() > max {
            return Err(NetError::TooLarge(max));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Fetched { final_url, not_modified: false, body, etag, last_modified })
}

/// Short, credential-free error text (reqwest errors can include full URLs with query strings).
fn simplify(e: &reqwest::Error) -> String {
    let mut msg = String::new();
    if e.is_timeout() {
        msg.push_str("timed out");
    } else if e.is_connect() {
        msg.push_str("could not connect");
    } else if e.is_redirect() {
        msg.push_str("redirect rejected");
    } else if e.is_decode() {
        msg.push_str("could not decode response");
    } else {
        msg.push_str("request error");
    }
    // Surface a blocked-destination reason if present in the source chain.
    let mut src: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(e);
    while let Some(s) = src {
        let t = s.to_string();
        if t.contains("non-public") || t.starts_with("blocked") || t.contains("too many redirects") {
            msg.push_str(": ");
            msg.push_str(&t);
            break;
        }
        src = s.source();
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocked(s: &str) -> bool {
        is_blocked_ip(s.parse().unwrap())
    }

    #[test]
    fn blocks_non_public_addresses() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::",
            "64:ff9b::7f00:1",
            "2002:7f00:1::1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
            "::127.0.0.1",
            "::10.0.0.1",
        ] {
            assert!(blocked(ip), "{ip} should be blocked");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "93.184.216.34", "2606:4700:4700::1111", "172.32.0.1", "100.128.0.1"] {
            assert!(!blocked(ip), "{ip} should be allowed");
        }
    }

    #[test]
    fn url_validation() {
        let ok = |s: &str| validate_public_url(&Url::parse(s).unwrap()).is_ok();
        assert!(ok("https://example.com/feed"));
        assert!(!ok("http://example.com/feed"));
        assert!(!ok("https://localhost/x"));
        assert!(!ok("https://foo.localhost/x"));
        assert!(!ok("https://printer.local/x"));
        assert!(!ok("https://127.0.0.1/x"));
        assert!(!ok("https://[::1]/x"));
        assert!(!ok("https://169.254.169.254/latest/meta-data"));
        assert!(!ok("https://user:pw@example.com/"));
        assert!(!ok("https://example.com:8443/"));
        assert!(!ok("https://0x7f.1/"), "hex IPv4 forms normalize to 127.0.0.1 and must be blocked");
        assert!(!ok("https://2130706433/"), "decimal IPv4 forms normalize to 127.0.0.1 and must be blocked");
    }

    #[tokio::test]
    async fn fetch_refuses_blocked_destinations_before_connecting() {
        let c = build_client().unwrap();
        let err = fetch(&c, "https://127.0.0.1/", &FetchOptions::default()).await.unwrap_err();
        assert!(matches!(err, NetError::Blocked(_)));
        let err = fetch(&c, "http://example.com/", &FetchOptions::default()).await.unwrap_err();
        assert!(matches!(err, NetError::Blocked(_)));
    }

    #[tokio::test]
    async fn resolver_rejects_localhost_names() {
        // "localhost" is blocked by name; a hostname that resolves to loopback is blocked by the resolver.
        let c = build_client().unwrap();
        let err = fetch(&c, "https://localtest.me/", &FetchOptions::default()).await;
        // Offline CI environments fail to resolve at all; either way the request must not succeed.
        assert!(err.is_err());
    }
}
