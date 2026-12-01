//! Built-in news sources and source management.
//!
//! Every feed below was requested on 2026-10-23 and returned a parseable RSS/Atom (or JSON) document.
//! Feeds change; the per-source status in the UI reports when one stops working.
//! Candidates that were checked and NOT enabled are documented in docs/data-sources.md.

use crate::db::now;
use crate::error::{invalid, AppError, AppResult};
use crate::net;
use rusqlite::{params, Connection};
use serde::Serialize;
use url::Url;

pub struct BuiltinSource {
    pub id: &'static str,
    pub name: &'static str,
    pub feed_url: &'static str,
    pub site_url: &'static str,
    /// publication | official | research
    pub kind: &'static str,
    pub default_enabled: bool,
}

pub const BUILTIN: &[BuiltinSource] = &[
    BuiltinSource {
        id: "bleepingcomputer",
        name: "BleepingComputer",
        feed_url: "https://www.bleepingcomputer.com/feed/",
        site_url: "https://www.bleepingcomputer.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "thehackernews",
        name: "The Hacker News",
        feed_url: "https://feeds.feedburner.com/TheHackersNews",
        site_url: "https://thehackernews.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "krebs",
        name: "Krebs on Security",
        feed_url: "https://krebsonsecurity.com/feed/",
        site_url: "https://krebsonsecurity.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "securityweek",
        name: "SecurityWeek",
        feed_url: "https://feeds.feedburner.com/securityweek",
        site_url: "https://www.securityweek.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "darkreading",
        name: "Dark Reading",
        feed_url: "https://www.darkreading.com/rss.xml",
        site_url: "https://www.darkreading.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "therecord",
        name: "The Record",
        feed_url: "https://therecord.media/feed",
        site_url: "https://therecord.media",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "cyberscoop",
        name: "CyberScoop",
        feed_url: "https://cyberscoop.com/feed/",
        site_url: "https://cyberscoop.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "helpnetsecurity",
        name: "Help Net Security",
        feed_url: "https://www.helpnetsecurity.com/feed/",
        site_url: "https://www.helpnetsecurity.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "infosecurity",
        name: "Infosecurity Magazine",
        feed_url: "https://www.infosecurity-magazine.com/rss/news/",
        site_url: "https://www.infosecurity-magazine.com",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "theregister-security",
        name: "The Register - Security",
        feed_url: "https://www.theregister.com/security/headlines.atom",
        site_url: "https://www.theregister.com/security/",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "arstechnica-security",
        name: "Ars Technica - Security",
        feed_url: "https://arstechnica.com/security/feed/",
        site_url: "https://arstechnica.com/security/",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "wired-security",
        name: "WIRED - Security",
        feed_url: "https://www.wired.com/feed/category/security/latest/rss",
        site_url: "https://www.wired.com/category/security/",
        kind: "publication",
        default_enabled: true,
    },
    BuiltinSource {
        id: "cisa-alerts",
        name: "CISA Alerts",
        feed_url: "https://www.cisa.gov/cybersecurity-advisories/alerts.xml",
        site_url: "https://www.cisa.gov/news-events/cybersecurity-advisories",
        kind: "official",
        default_enabled: true,
    },
    BuiltinSource {
        id: "ncsc-uk",
        name: "UK NCSC",
        feed_url: "https://www.ncsc.gov.uk/api/1/services/v1/all-rss-feed.xml",
        site_url: "https://www.ncsc.gov.uk",
        kind: "official",
        default_enabled: true,
    },
    BuiltinSource {
        id: "cccs",
        name: "Canadian Centre for Cyber Security",
        feed_url: "https://www.cyber.gc.ca/api/cccs/rss/v1/get?feed=alerts_advisories&lang=en",
        site_url: "https://www.cyber.gc.ca",
        kind: "official",
        default_enabled: true,
    },
    BuiltinSource {
        id: "sans-isc",
        name: "SANS Internet Storm Center",
        feed_url: "https://isc.sans.edu/rssfeed.xml",
        site_url: "https://isc.sans.edu",
        kind: "research",
        default_enabled: true,
    },
    BuiltinSource {
        id: "portswigger-research",
        name: "PortSwigger Research",
        feed_url: "https://portswigger.net/research/rss",
        site_url: "https://portswigger.net/research",
        kind: "research",
        default_enabled: true,
    },
    BuiltinSource {
        id: "schneier",
        name: "Schneier on Security",
        feed_url: "https://www.schneier.com/feed/atom/",
        site_url: "https://www.schneier.com",
        kind: "research",
        default_enabled: true,
    },
    BuiltinSource {
        id: "dfir-report",
        name: "The DFIR Report",
        feed_url: "https://thedfirreport.com/feed/",
        site_url: "https://thedfirreport.com",
        kind: "research",
        default_enabled: true,
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct NewsSource {
    pub id: String,
    pub name: String,
    pub feed_url: String,
    pub site_url: String,
    pub kind: String,
    pub official: bool,
    pub builtin: bool,
    pub enabled: bool,
    pub last_attempt_at: Option<String>,
    pub last_success_at: Option<String>,
    pub last_error: Option<String>,
    pub consecutive_failures: i64,
    pub article_count: i64,
    pub unread_count: i64,
}

/// Insert built-in sources and refresh their metadata, preserving the user's enabled/disabled choice.
pub fn seed(conn: &Connection) -> AppResult<()> {
    for s in BUILTIN {
        conn.execute(
            "INSERT INTO news_sources (id, name, feed_url, site_url, kind, official, builtin, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, feed_url = excluded.feed_url,
                site_url = excluded.site_url, kind = excluded.kind, official = excluded.official, builtin = 1",
            params![s.id, s.name, s.feed_url, s.site_url, s.kind, (s.kind == "official") as i64, s.default_enabled as i64],
        )?;
    }
    Ok(())
}

pub fn list(conn: &Connection) -> AppResult<Vec<NewsSource>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.name, s.feed_url, s.site_url, s.kind, s.official, s.builtin, s.enabled, s.last_attempt_at,
                s.last_success_at, s.last_error, s.consecutive_failures,
                (SELECT COUNT(*) FROM news_articles a WHERE a.source_id = s.id),
                (SELECT COUNT(*) FROM news_articles a WHERE a.source_id = s.id AND a.is_read = 0)
         FROM news_sources s ORDER BY s.official DESC, s.name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(NewsSource {
                id: r.get(0)?,
                name: r.get(1)?,
                feed_url: r.get(2)?,
                site_url: r.get(3)?,
                kind: r.get(4)?,
                official: r.get::<_, i64>(5)? != 0,
                builtin: r.get::<_, i64>(6)? != 0,
                enabled: r.get::<_, i64>(7)? != 0,
                last_attempt_at: r.get(8)?,
                last_success_at: r.get(9)?,
                last_error: r.get(10)?,
                consecutive_failures: r.get(11)?,
                article_count: r.get(12)?,
                unread_count: r.get(13)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn set_enabled(conn: &Connection, id: &str, enabled: bool) -> AppResult<()> {
    let n = conn.execute("UPDATE news_sources SET enabled = ?1 WHERE id = ?2", params![enabled as i64, id])?;
    if n == 0 {
        return Err(AppError::NotFound(format!("News source {id} not found")));
    }
    Ok(())
}

pub fn add_custom(conn: &Connection, name: &str, feed_url: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(|c| c.is_control()) {
        return invalid("Source name must be 1-80 characters");
    }
    let url = Url::parse(feed_url.trim()).map_err(|_| AppError::Invalid("Invalid feed URL".into()))?;
    net::validate_public_url(&url).map_err(|e| AppError::Invalid(format!("Feed URL rejected: {e}")))?;
    let site = format!("{}://{}", url.scheme(), url.host_str().unwrap_or_default());
    let id = format!("custom-{}", slug(name));
    let exists: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM news_sources WHERE id = ?1 OR feed_url = ?2)", params![id, url.as_str()], |r| r.get(0))?;
    if exists {
        return invalid("A source with this name or feed URL already exists");
    }
    conn.execute(
        "INSERT INTO news_sources (id, name, feed_url, site_url, kind, official, builtin, enabled) VALUES (?1, ?2, ?3, ?4, 'custom', 0, 0, 1)",
        params![id, name, url.as_str(), site],
    )?;
    Ok(id)
}

pub fn remove_custom(conn: &Connection, id: &str) -> AppResult<()> {
    let n = conn.execute("DELETE FROM news_sources WHERE id = ?1 AND builtin = 0", [id])?;
    if n == 0 {
        return invalid("Only custom sources can be removed (built-in sources can be disabled)");
    }
    Ok(())
}

fn slug(name: &str) -> String {
    let s: String = name.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-")
}

pub fn history(conn: &Connection, source_id: Option<&str>, limit: i64) -> AppResult<Vec<RefreshRecord>> {
    let mut stmt = conn.prepare(
        "SELECT h.id, h.source_id, s.name, h.started_at, h.finished_at, h.status, h.new_articles, h.message
         FROM news_refresh_history h JOIN news_sources s ON s.id = h.source_id
         WHERE (?1 IS NULL OR h.source_id = ?1) ORDER BY h.finished_at DESC, h.id DESC LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![source_id, limit.clamp(1, 500)], |r| {
            Ok(RefreshRecord {
                id: r.get(0)?,
                source_id: r.get(1)?,
                source_name: r.get(2)?,
                started_at: r.get(3)?,
                finished_at: r.get(4)?,
                status: r.get(5)?,
                new_articles: r.get(6)?,
                message: r.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[derive(Debug, Serialize)]
pub struct RefreshRecord {
    pub id: i64,
    pub source_id: String,
    pub source_name: String,
    pub started_at: String,
    pub finished_at: String,
    pub status: String,
    pub new_articles: i64,
    pub message: Option<String>,
}

/// Record an attempt outcome and trim old history.
#[allow(clippy::too_many_arguments)]
pub fn record_attempt(
    conn: &Connection,
    source_id: &str,
    started_at: &str,
    status: &str,
    new_articles: usize,
    message: Option<&str>,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> AppResult<()> {
    let t = now();
    conn.execute(
        "INSERT INTO news_refresh_history (source_id, started_at, finished_at, status, new_articles, message) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![source_id, started_at, t, status, new_articles as i64, message],
    )?;
    if status == "error" {
        conn.execute(
            "UPDATE news_sources SET last_attempt_at = ?1, last_error = ?2, consecutive_failures = consecutive_failures + 1 WHERE id = ?3",
            params![t, message, source_id],
        )?;
    } else {
        conn.execute(
            "UPDATE news_sources SET last_attempt_at = ?1, last_success_at = ?1, last_error = NULL, consecutive_failures = 0,
                etag = COALESCE(?2, etag), last_modified = COALESCE(?3, last_modified) WHERE id = ?4",
            params![t, etag, last_modified, source_id],
        )?;
    }
    conn.execute(
        "DELETE FROM news_refresh_history WHERE source_id = ?1 AND id NOT IN
            (SELECT id FROM news_refresh_history WHERE source_id = ?1 ORDER BY id DESC LIMIT 50)",
        [source_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    #[test]
    fn builtin_feeds_are_valid_public_https_urls() {
        let mut ids = std::collections::HashSet::new();
        for s in BUILTIN {
            assert!(ids.insert(s.id), "duplicate id {}", s.id);
            let u = Url::parse(s.feed_url).unwrap();
            net::validate_public_url(&u).unwrap_or_else(|e| panic!("{}: {e}", s.id));
        }
    }

    #[test]
    fn seed_preserves_user_choice() {
        let c = open_memory();
        seed(&c).unwrap();
        set_enabled(&c, "krebs", false).unwrap();
        seed(&c).unwrap();
        let krebs = list(&c).unwrap().into_iter().find(|s| s.id == "krebs").unwrap();
        assert!(!krebs.enabled);
        assert!(list(&c).unwrap().iter().any(|s| s.official && s.id == "cisa-alerts"));
        assert!(set_enabled(&c, "nope", true).is_err());
    }

    #[test]
    fn custom_sources() {
        let c = open_memory();
        seed(&c).unwrap();
        let id = add_custom(&c, "My Blog", "https://example.com/feed.xml").unwrap();
        assert_eq!(id, "custom-my-blog");
        assert!(add_custom(&c, "My Blog", "https://example.com/other.xml").is_err());
        assert!(add_custom(&c, "x", "http://example.com/feed").is_err());
        assert!(add_custom(&c, "x", "https://127.0.0.1/feed").is_err());
        assert!(remove_custom(&c, "krebs").is_err());
        remove_custom(&c, &id).unwrap();
    }

    #[test]
    fn attempt_history_and_status() {
        let c = open_memory();
        seed(&c).unwrap();
        record_attempt(&c, "krebs", "t0", "error", 0, Some("HTTP 500"), None, None).unwrap();
        record_attempt(&c, "krebs", "t0", "error", 0, Some("HTTP 500"), None, None).unwrap();
        let s = list(&c).unwrap().into_iter().find(|s| s.id == "krebs").unwrap();
        assert_eq!(s.consecutive_failures, 2);
        assert_eq!(s.last_error.as_deref(), Some("HTTP 500"));
        record_attempt(&c, "krebs", "t0", "ok", 3, None, Some("\"abc\""), None).unwrap();
        let s = list(&c).unwrap().into_iter().find(|s| s.id == "krebs").unwrap();
        assert_eq!(s.consecutive_failures, 0);
        assert!(s.last_error.is_none() && s.last_success_at.is_some());
        assert_eq!(history(&c, Some("krebs"), 10).unwrap().len(), 3);
    }
}
