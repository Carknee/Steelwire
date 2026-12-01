//! Small validated key/value settings store.

use crate::error::{invalid, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeMap;

pub const NEWS_AUTO_REFRESH: &str = "news.auto_refresh";
pub const NEWS_REFRESH_MINUTES: &str = "news.refresh_minutes";
/// Days to keep news; 0 keeps everything. Saved articles are never removed.
pub const NEWS_RETENTION_DAYS: &str = "news.retention_days";
pub const DEFAULT_RETENTION_DAYS: i64 = 90;
pub const MIN_RETENTION_DAYS: i64 = 7;
pub const MAX_RETENTION_DAYS: i64 = 3650;
pub const OLLAMA_URL: &str = "ollama.base_url";
pub const OLLAMA_MODEL: &str = "ollama.model";
pub const WEB_ENABLED: &str = "web.enabled";
pub const WEB_PORT: &str = "web.port";
pub const WEB_HOSTS: &str = "web.allowed_hosts";
pub const DEFAULT_WEB_PORT: u16 = 47321;
/// Make the News briefing in the background when local AI is available (on unless turned off).
pub const AI_BRIEFING: &str = "ai.briefing";
/// The Relevant to Me list: products, vendors and services, one per line.
pub const WATCHLIST: &str = "relevance.watchlist";
pub const WATCHLIST_MAX: usize = 30;

pub const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434";
pub const MIN_REFRESH_MINUTES: i64 = 5;
pub const MAX_REFRESH_MINUTES: i64 = 24 * 60;
pub const DEFAULT_REFRESH_MINUTES: i64 = 15;

#[derive(Debug, Serialize)]
pub struct Settings {
    pub news_auto_refresh: bool,
    pub news_refresh_minutes: i64,
    /// 0 = keep all news.
    pub news_retention_days: i64,
    pub ollama_url: String,
    pub ollama_model: Option<String>,
    pub web_enabled: bool,
    pub web_port: u16,
    /// Extra host names allowed for private-network access (stored comma-separated).
    pub web_allowed_hosts: Vec<String>,
    pub ai_briefing: bool,
    pub watchlist: Vec<String>,
}

/// Parse the Relevant to Me list: one item per line (commas also separate), trimmed, duplicates (ignoring case) dropped,
/// each 2-60 characters with no control characters, at most 30.
pub fn parse_watchlist(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for item in raw.split(['\n', ',']).map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty()) {
        if item.chars().count() < 2 || item.chars().count() > 60 || item.chars().any(char::is_control) {
            return Err(format!("“{item}” must be 2 to 60 characters."));
        }
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&item)) {
            out.push(item);
        }
    }
    if out.len() > WATCHLIST_MAX {
        return Err(format!("List at most {WATCHLIST_MAX} items."));
    }
    Ok(out)
}

pub fn get(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

fn put(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value])?;
    Ok(())
}

pub fn load(conn: &Connection) -> AppResult<Settings> {
    let minutes =
        get(conn, NEWS_REFRESH_MINUTES)?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(DEFAULT_REFRESH_MINUTES).clamp(MIN_REFRESH_MINUTES, MAX_REFRESH_MINUTES);
    Ok(Settings {
        news_auto_refresh: get(conn, NEWS_AUTO_REFRESH)?.map(|v| v == "true").unwrap_or(true),
        news_refresh_minutes: minutes,
        news_retention_days: get(conn, NEWS_RETENTION_DAYS)?
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|d| *d == 0 || (MIN_RETENTION_DAYS..=MAX_RETENTION_DAYS).contains(d))
            .unwrap_or(DEFAULT_RETENTION_DAYS),
        ollama_url: get(conn, OLLAMA_URL)?.unwrap_or_else(|| DEFAULT_OLLAMA_URL.to_string()),
        ollama_model: get(conn, OLLAMA_MODEL)?.filter(|m| !m.is_empty()),
        web_enabled: get(conn, WEB_ENABLED)?.map(|v| v == "true").unwrap_or(false),
        web_port: get(conn, WEB_PORT)?.and_then(|v| v.parse::<u16>().ok()).filter(|p| *p >= 1024).unwrap_or(DEFAULT_WEB_PORT),
        web_allowed_hosts: get(conn, WEB_HOSTS)?.and_then(|v| crate::web::parse_hosts(&v).ok()).unwrap_or_default(),
        ai_briefing: get(conn, AI_BRIEFING)?.map(|v| v == "true").unwrap_or(true),
        watchlist: get(conn, WATCHLIST)?.and_then(|v| parse_watchlist(&v).ok()).unwrap_or_default(),
    })
}

/// Apply a partial update. Unknown keys and invalid values are rejected.
pub fn update(conn: &Connection, changes: &BTreeMap<String, String>) -> AppResult<Settings> {
    for (k, v) in changes {
        match k.as_str() {
            NEWS_AUTO_REFRESH => {
                if v != "true" && v != "false" {
                    return invalid("news.auto_refresh must be true or false");
                }
            }
            NEWS_REFRESH_MINUTES => match v.parse::<i64>() {
                Ok(m) if (MIN_REFRESH_MINUTES..=MAX_REFRESH_MINUTES).contains(&m) => {}
                _ => return invalid(format!("Refresh interval must be {MIN_REFRESH_MINUTES}-{MAX_REFRESH_MINUTES} minutes")),
            },
            NEWS_RETENTION_DAYS => match v.parse::<i64>() {
                Ok(d) if d == 0 || (MIN_RETENTION_DAYS..=MAX_RETENTION_DAYS).contains(&d) => {}
                _ => return invalid(format!("Keep news for {MIN_RETENTION_DAYS}-{MAX_RETENTION_DAYS} days, or 0 to keep everything")),
            },
            OLLAMA_URL => {
                crate::ollama::validate_base_url(v)?;
            }
            WEB_ENABLED => {
                if v != "true" && v != "false" {
                    return invalid("web.enabled must be true or false");
                }
            }
            WEB_PORT => match v.parse::<u16>() {
                Ok(p) if p >= 1024 => {}
                _ => return invalid("The web interface port must be a number from 1024 to 65535"),
            },
            WEB_HOSTS => {
                if let Err(e) = crate::web::parse_hosts(v) {
                    return invalid(e);
                }
            }
            AI_BRIEFING => {
                if v != "true" && v != "false" {
                    return invalid("ai.briefing must be true or false");
                }
            }
            WATCHLIST => {
                if let Err(e) = parse_watchlist(v) {
                    return invalid(e);
                }
            }
            OLLAMA_MODEL => {
                if v.len() > 200 || v.chars().any(|c| c.is_control()) {
                    return invalid("Invalid model name");
                }
            }
            _ => return invalid(format!("Unknown setting: {k}")),
        }
    }
    for (k, v) in changes {
        match k.as_str() {
            // stored normalised, one per line
            WATCHLIST => put(conn, k, &parse_watchlist(v).unwrap_or_default().join("\n"))?,
            _ => put(conn, k, v)?,
        }
    }
    if changes.contains_key(WATCHLIST) {
        // earlier results were checked against the old list: check everything again
        conn.execute("DELETE FROM article_relevance", [])?;
    }
    load(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    #[test]
    fn web_interface_is_off_by_default_and_validates_its_port() {
        let c = open_memory();
        let s = load(&c).unwrap();
        assert!(!s.web_enabled, "the web interface must be opt-in");
        assert_eq!(s.web_port, DEFAULT_WEB_PORT);
        let mut ch = BTreeMap::new();
        ch.insert(WEB_ENABLED.to_string(), "true".to_string());
        ch.insert(WEB_PORT.to_string(), "50123".to_string());
        let s = update(&c, &ch).unwrap();
        assert!(s.web_enabled && s.web_port == 50123);
        for bad in ["80", "1023", "65536", "abc", "-5", ""] {
            let mut ch = BTreeMap::new();
            ch.insert(WEB_PORT.to_string(), bad.to_string());
            assert!(update(&c, &ch).is_err(), "port {bad:?} must be refused");
        }
        let mut ch = BTreeMap::new();
        ch.insert(WEB_ENABLED.to_string(), "yes".to_string());
        assert!(update(&c, &ch).is_err());
        assert_eq!(load(&c).unwrap().web_port, 50123, "a refused change leaves the saved value alone");
    }

    #[test]
    fn defaults_and_validation() {
        let c = open_memory();
        let s = load(&c).unwrap();
        assert!(s.news_auto_refresh);
        assert_eq!(s.news_refresh_minutes, 15);
        assert_eq!(s.ollama_url, DEFAULT_OLLAMA_URL);
        assert_eq!(s.news_retention_days, 90, "news is kept 90 days unless changed");
        for (v, ok) in [("0", true), ("7", true), ("365", true), ("3", false), ("-1", false), ("9999", false), ("x", false)] {
            let mut ch = BTreeMap::new();
            ch.insert(NEWS_RETENTION_DAYS.to_string(), v.to_string());
            assert_eq!(update(&c, &ch).is_ok(), ok, "retention {v}");
        }
        assert_eq!(load(&c).unwrap().news_retention_days, 365);

        let mut ch = BTreeMap::new();
        ch.insert(NEWS_REFRESH_MINUTES.to_string(), "1".to_string());
        assert!(update(&c, &ch).is_err());
        ch.insert(NEWS_REFRESH_MINUTES.to_string(), "30".to_string());
        assert_eq!(update(&c, &ch).unwrap().news_refresh_minutes, 30);

        let mut bad = BTreeMap::new();
        bad.insert("nope".to_string(), "x".to_string());
        assert!(update(&c, &bad).is_err());
        let mut bad = BTreeMap::new();
        bad.insert(OLLAMA_URL.to_string(), "http://evil.example.com:11434".to_string());
        assert!(update(&c, &bad).is_err());
    }

    #[test]
    fn the_relevant_to_me_list_is_cleaned_and_validated() {
        assert_eq!(parse_watchlist("Windows 11\n  Fortinet ,chrome\n\nCHROME\n").unwrap(), vec!["Windows 11", "Fortinet", "chrome"]);
        assert!(parse_watchlist("x").is_err(), "too short");
        assert!(parse_watchlist(&"a".repeat(61)).is_err(), "too long");
        let many: Vec<String> = (0..31).map(|i| format!("item{i}")).collect();
        assert!(parse_watchlist(&many.join("\n")).is_err(), "at most 30");
        let c = open_memory();
        let s = load(&c).unwrap();
        assert!(s.watchlist.is_empty() && s.ai_briefing, "empty list, briefing on, by default");
        let mut ch = BTreeMap::new();
        ch.insert(WATCHLIST.to_string(), "Fortinet, Microsoft 365".to_string());
        ch.insert(AI_BRIEFING.to_string(), "false".to_string());
        let s = update(&c, &ch).unwrap();
        assert_eq!(s.watchlist, vec!["Fortinet", "Microsoft 365"]);
        assert!(!s.ai_briefing);
        assert_eq!(get(&c, WATCHLIST).unwrap().as_deref(), Some("Fortinet\nMicrosoft 365"), "stored one per line");
    }
}
