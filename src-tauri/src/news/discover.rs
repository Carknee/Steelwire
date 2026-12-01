//! Adding a news source from just a link. Paste a feed address, or any page of a site (its home page, an article):
//! Steelwire finds the site's RSS or Atom feed and names the source after the feed's own title.
//!
//! How it looks: the link itself, if it already is a feed; otherwise the feeds the page announces in its `<head>`
//! (`<link rel="alternate" type="application/rss+xml">`), then a few addresses sites commonly use (`/feed`, `/rss`…).
//! At most a handful of requests, each through `net::fetch` (HTTPS only, public addresses only, size and time capped,
//! redirects re-checked). The page's HTML is only searched as text for those links; it is never rendered or stored.

use super::sources;
use super::store::clean_text;
use crate::error::{AppError, AppResult};
use crate::net::{self, FetchOptions, FEED_MAX_BYTES};
use crate::state::Shared;
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;
use url::Url;

/// Addresses sites commonly publish their feed at, tried only when the page announces none.
const COMMON_PATHS: &[&str] = &["/feed", "/rss", "/feed.xml", "/rss.xml", "/atom.xml", "/index.xml"];
/// Only the start of a page is searched for feed links: they live in `<head>`.
const HEAD_BYTES: usize = 512 * 1024;
const ACCEPT: &str = "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.9, text/html;q=0.8, */*;q=0.5";

static LINK_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<link\b[^>]*>").expect("link tag"));
static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)\b(rel|type|href|title)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).expect("attr"));

#[derive(Debug, Serialize)]
pub struct AddedSource {
    pub id: String,
    pub name: String,
    pub feed_url: String,
}

/// What was typed, as an HTTPS URL: a bare `example.com/blog` gets `https://`, and anything that isn't a web link is
/// refused before any request is made.
pub fn normalize_link(raw: &str) -> AppResult<Url> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(AppError::Invalid("Paste a link to a news site or its feed".into()));
    }
    if raw.len() > 2048 || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::Invalid("That doesn't look like a link".into()));
    }
    let with_scheme = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}") };
    let url = Url::parse(&with_scheme).map_err(|_| AppError::Invalid("That doesn't look like a link".into()))?;
    net::validate_public_url(&url).map_err(|e| AppError::Invalid(format!("That link can't be used: {e}")))?;
    Ok(url)
}

/// Feed links a page announces in its `<head>`, resolved against the page's address, RSS and Atom only.
pub fn announced_feeds(html: &str, page: &Url) -> Vec<Url> {
    let head = match html.char_indices().nth(HEAD_BYTES) {
        Some((i, _)) => &html[..i],
        None => html,
    };
    let mut out = Vec::new();
    for tag in LINK_TAG.find_iter(head) {
        let (mut rel, mut kind, mut href) = (String::new(), String::new(), None);
        for c in ATTR.captures_iter(tag.as_str()) {
            let v = c.get(2).or(c.get(3)).or(c.get(4)).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
            match c[1].to_ascii_lowercase().as_str() {
                "rel" => rel = v.to_ascii_lowercase(),
                "type" => kind = v.to_ascii_lowercase(),
                "href" => href = Some(v),
                _ => {}
            }
        }
        let is_feed = rel.split_whitespace().any(|r| r == "alternate") && (kind.contains("rss+xml") || kind.contains("atom+xml"));
        if let (true, Some(h)) = (is_feed, href) {
            if let Ok(u) = page.join(&html_escape::decode_html_entities(&h)) {
                if net::validate_public_url(&u).is_ok() && !out.contains(&u) {
                    out.push(u);
                }
            }
        }
    }
    out
}

/// A feed's own title, cleaned for use as the source's name (1–80 characters), if it has one.
fn feed_title(body: &[u8]) -> Option<Option<String>> {
    let feed = feed_rs::parser::parse(body).ok()?;
    let title = feed.title.map(|t| clean_text(&t.content, 80)).filter(|t| !t.is_empty());
    Some(title)
}

struct Found {
    url: Url,
    title: Option<String>,
}

async fn get(shared: &Shared, url: &Url) -> Option<net::Fetched> {
    let opts = FetchOptions { max_bytes: FEED_MAX_BYTES, accept: Some(ACCEPT), ..Default::default() };
    net::fetch(&shared.http, url.as_str(), &opts).await.ok()
}

/// Find the feed behind a link. The link itself is fetched first; if it isn't a feed, the feeds its page announces
/// are tried, then the common addresses.
async fn find_feed(shared: &Shared, link: &Url) -> AppResult<Found> {
    let first = net::fetch(&shared.http, link.as_str(), &FetchOptions { max_bytes: FEED_MAX_BYTES, accept: Some(ACCEPT), ..Default::default() })
        .await
        .map_err(|e| AppError::Invalid(format!("Couldn't open that link: {e}")))?;
    let page = Url::parse(&first.final_url).unwrap_or_else(|_| link.clone());
    if let Some(title) = feed_title(&first.body) {
        return Ok(Found { url: page, title });
    }
    let html = String::from_utf8_lossy(&first.body);
    let mut candidates = announced_feeds(&html, &page);
    candidates.truncate(3);
    if candidates.is_empty() {
        candidates = COMMON_PATHS.iter().filter_map(|p| page.join(p).ok()).collect();
    }
    for c in candidates {
        if let Some(f) = get(shared, &c).await {
            if let Some(title) = feed_title(&f.body) {
                return Ok(Found { url: Url::parse(&f.final_url).unwrap_or(c), title });
            }
        }
    }
    Err(AppError::Invalid("No RSS or Atom feed found at that link. Try the site's feed address (often ending in /feed or /rss).".into()))
}

/// A readable name for the source: the feed's title, or the site's host without `www.`.
fn source_name(found: &Found) -> String {
    found.title.clone().unwrap_or_else(|| found.url.host_str().unwrap_or("Custom feed").trim_start_matches("www.").to_string())
}

/// Add a news source from a link to a site or a feed.
pub async fn add_from_link(shared: &Shared, raw: &str) -> AppResult<AddedSource> {
    let link = normalize_link(raw)?;
    let found = find_feed(shared, &link).await?;
    let mut name = source_name(&found);
    let db = shared.db()?;
    let existing = sources::list(&db)?;
    let host = found.url.host_str().unwrap_or_default().trim_start_matches("www.").to_ascii_lowercase();
    let same_site = |u: &str| Url::parse(u).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_ascii_lowercase())) == Some(host.clone());
    if let Some(s) = existing.iter().find(|s| s.feed_url == found.url.as_str() || (s.name.eq_ignore_ascii_case(&name) && same_site(&s.feed_url))) {
        return Err(AppError::Invalid(format!("{} is already in your list.", s.name)));
    }
    // two different sites can share a feed title ("News", "Blog"): tell them apart by site
    if existing.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) {
        name = format!("{name} ({host})").chars().take(80).collect();
    }
    let id = sources::add_custom(&db, &name, found.url.as_str())?;
    Ok(AddedSource { id, name, feed_url: found.url.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live check against real sites: cargo test live_discovery -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "uses the network"]
    async fn live_discovery() {
        let shared = std::sync::Arc::new(Shared::new(crate::db::open_memory(), net::build_client().unwrap()));
        crate::news::sources::seed(&shared.db().unwrap()).unwrap();
        for link in ["schneier.com", "https://www.malwarebytes.com/blog", "https://unit42.paloaltonetworks.com/", "https://www.bleepingcomputer.com/feed/"] {
            match add_from_link(&shared, link).await {
                Ok(a) => println!("{link:45} -> {} | {}", a.name, a.feed_url),
                Err(e) => println!("{link:45} -> error: {e}"),
            }
        }
    }

    #[test]
    fn links_are_normalized_and_unsafe_ones_refused_before_any_request() {
        assert_eq!(normalize_link("bleepingcomputer.com").unwrap().as_str(), "https://bleepingcomputer.com/");
        assert_eq!(normalize_link(" https://example.com/blog ").unwrap().as_str(), "https://example.com/blog");
        for bad in [
            "",
            "not a link",
            "http://example.com/feed",
            "file:///C:/Windows/win.ini",
            "https://127.0.0.1/feed",
            "https://localhost/feed",
            "https://10.0.0.5/rss",
            "javascript:alert(1)",
        ] {
            assert!(normalize_link(bad).is_err(), "{bad} must be refused");
        }
    }

    #[test]
    fn announced_feeds_are_found_resolved_and_filtered() {
        let page = Url::parse("https://news.example.com/blog/").unwrap();
        let html = r#"<html><head>
            <link rel="stylesheet" href="/style.css">
            <link rel="alternate" type="application/rss+xml" title="Main" href="/feed.xml">
            <LINK href='https://news.example.com/atom' TYPE='application/atom+xml' REL='alternate'>
            <link rel="alternate" type="application/rss+xml" href="/feed.xml">
            <link rel="alternate" type="application/json" href="/feed.json">
            <link rel="alternate" type="application/rss+xml" href="http://insecure.example.com/rss">
            <link rel="alternate" type="application/rss+xml" href="https://192.168.1.1/rss">
            <link rel="alternate" type="application/rss+xml" href="comments/feed?a=1&amp;b=2">
        </head><body></body></html>"#;
        let feeds: Vec<String> = announced_feeds(html, &page).iter().map(|u| u.to_string()).collect();
        assert_eq!(
            feeds,
            vec!["https://news.example.com/feed.xml", "https://news.example.com/atom", "https://news.example.com/blog/comments/feed?a=1&b=2"],
            "relative links resolve, duplicates collapse, and non-feed, plain-http and private-address links are dropped"
        );
        assert!(announced_feeds("<html>no head links</html>", &page).is_empty());
    }

    #[test]
    fn a_feed_names_the_source_and_a_page_does_not_parse_as_one() {
        let rss = br#"<?xml version="1.0"?><rss version="2.0"><channel><title>  Example   Security &lt;b&gt;Blog&lt;/b&gt; </title><link>https://example.com</link><item><title>t</title><link>https://example.com/a</link></item></channel></rss>"#;
        assert_eq!(feed_title(rss), Some(Some("Example Security Blog".to_string())));
        assert_eq!(feed_title(b"<html><body>not a feed</body></html>"), None);
        let untitled = Found { url: Url::parse("https://www.example.org/rss").unwrap(), title: None };
        assert_eq!(source_name(&untitled), "example.org");
    }
}
