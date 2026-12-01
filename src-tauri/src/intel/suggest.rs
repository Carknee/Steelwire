//! Type-ahead suggestions for the CVE tool. Everything comes from data already on this computer (the downloaded CISA
//! KEV catalog, CVEs you looked up before, and CVEs mentioned in cached news), so typing never sends anything anywhere.
//! The catalog only lists *known-exploited* CVEs, so a CVE that is not in it is simply not suggested; it can still be
//! typed in full and looked up.

use crate::error::AppResult;
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CveSuggestion {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// Where it came from, joined with " · " when several sources know it.
    pub source: String,
}

enum Mode {
    Recent,
    Prefix(String),
    Text(String),
}

/// "2024-3", "cve2024", "CVE-2024-3" → "CVE-2024-3". None when the text is not id-shaped.
fn id_prefix(q: &str) -> Option<String> {
    let t: String = q.trim().to_ascii_uppercase().chars().filter(|c| !c.is_whitespace()).collect();
    let rest = t.strip_prefix("CVE").unwrap_or(&t).trim_start_matches('-');
    if rest.is_empty() {
        return if t.starts_with("CVE") { Some("CVE-".into()) } else { None };
    }
    if rest.starts_with(|c: char| c.is_ascii_digit()) && rest.chars().all(|c| c.is_ascii_digit() || c == '-') {
        Some(format!("CVE-{rest}"))
    } else {
        None
    }
}

fn like_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

struct Acc {
    list: Vec<CveSuggestion>,
}

impl Acc {
    fn add(&mut self, id: &str, title: Option<String>, detail: String, source: &str) {
        if let Some(e) = self.list.iter_mut().find(|e| e.id == id) {
            if e.title.is_empty() {
                if let Some(t) = title {
                    e.title = t;
                }
            }
            if !e.source.contains(source) {
                e.source = format!("{} · {source}", e.source);
            }
            return;
        }
        self.list.push(CveSuggestion { id: id.to_string(), title: title.unwrap_or_default(), detail, source: source.to_string() });
    }
}

fn short(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>().trim_end())
    }
}

pub fn cve_suggestions(conn: &Connection, query: &str, limit: usize) -> AppResult<Vec<CveSuggestion>> {
    let limit = limit.clamp(1, 20);
    let q = query.trim();
    let mode = if q.is_empty() {
        Mode::Recent
    } else if let Some(p) = id_prefix(q) {
        Mode::Prefix(p)
    } else {
        Mode::Text(q.to_lowercase())
    };
    let mut acc = Acc { list: Vec::new() };

    // 1) CVEs this user already looked up
    let recent_lookups = |acc: &mut Acc| -> AppResult<()> {
        let (sql, arg) = match &mode {
            Mode::Recent => ("SELECT value FROM entities WHERE type = 'cve' ORDER BY created_at DESC, id DESC LIMIT ?2".to_string(), "%".to_string()),
            Mode::Prefix(p) => (
                "SELECT value FROM entities WHERE type = 'cve' AND value LIKE ?1 ESCAPE '\\' ORDER BY value DESC LIMIT ?2".to_string(),
                format!("{}%", like_escape(p)),
            ),
            Mode::Text(_) => return Ok(()),
        };
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![arg, limit as i64], |r| r.get::<_, String>(0))?;
        for id in rows {
            acc.add(&id?, None, "You looked this up before".into(), "Your Lookups");
        }
        Ok(())
    };

    // 2) the CISA known-exploited catalog
    let kev = |acc: &mut Acc| -> AppResult<()> {
        let (sql, arg) = match &mode {
            Mode::Recent => ("SELECT cve_id, vendor, product, name, date_added FROM kev_entries ORDER BY date_added DESC, cve_id DESC LIMIT ?2".to_string(), String::new()),
            Mode::Prefix(p) => ("SELECT cve_id, vendor, product, name, date_added FROM kev_entries WHERE cve_id LIKE ?1 ESCAPE '\\' ORDER BY cve_id DESC LIMIT ?2".to_string(), format!("{}%", like_escape(p))),
            Mode::Text(t) => (
                "SELECT cve_id, vendor, product, name, date_added FROM kev_entries
                 WHERE lower(coalesce(vendor,'') || ' ' || coalesce(product,'') || ' ' || coalesce(name,'')) LIKE ?1 ESCAPE '\\' OR lower(coalesce(short_description,'')) LIKE ?1 ESCAPE '\\' OR cve_id LIKE ?1 ESCAPE '\\'
                 ORDER BY date_added DESC, cve_id DESC LIMIT ?2".to_string(),
                format!("%{}%", like_escape(t)),
            ),
        };
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![arg, limit as i64], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?;
        for row in rows {
            let (id, vendor, product, name, added) = row?;
            let vp = format!("{} {}", vendor.unwrap_or_default(), product.unwrap_or_default()).trim().to_string();
            let title = name.filter(|n| !n.is_empty()).unwrap_or_else(|| vp.clone());
            let detail = match (vp.is_empty(), added) {
                (false, Some(a)) => format!("{vp} · added to the list {a}"),
                (false, None) => vp,
                (true, Some(a)) => format!("added to the list {a}"),
                (true, None) => String::new(),
            };
            acc.add(&id, Some(short(&title, 90)), detail, "Known Exploited");
        }
        Ok(())
    };

    // 3) CVEs mentioned in cached headlines
    let news = |acc: &mut Acc| -> AppResult<()> {
        let (sql, arg) = match &mode {
            Mode::Recent => ("SELECT title, cves FROM news_articles WHERE cves != '[]' ORDER BY sort_at DESC LIMIT ?2".to_string(), String::new()),
            Mode::Prefix(p) => (
                "SELECT title, cves FROM news_articles WHERE cves LIKE ?1 ESCAPE '\\' ORDER BY sort_at DESC LIMIT ?2".to_string(),
                format!("%{}%", like_escape(p)),
            ),
            Mode::Text(t) => (
                "SELECT title, cves FROM news_articles WHERE cves != '[]' AND lower(title) LIKE ?1 ESCAPE '\\' ORDER BY sort_at DESC LIMIT ?2".to_string(),
                format!("%{}%", like_escape(t)),
            ),
        };
        let mut st = conn.prepare(&sql)?;
        let rows = st.query_map(params![arg, (limit * 3) as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (title, cves) = row?;
            for id in serde_json::from_str::<Vec<String>>(&cves).unwrap_or_default() {
                if let Mode::Prefix(p) = &mode {
                    if !id.starts_with(p.as_str()) {
                        continue;
                    }
                }
                acc.add(&id, None, format!("In the news: {}", short(&title, 80)), "In the News");
            }
        }
        Ok(())
    };

    match mode {
        Mode::Recent => {
            recent_lookups(&mut acc)?;
            kev(&mut acc)?;
            news(&mut acc)?;
        }
        _ => {
            kev(&mut acc)?;
            recent_lookups(&mut acc)?;
            news(&mut acc)?;
        }
    }
    acc.list.truncate(limit);
    Ok(acc.list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::entities as inv;
    use crate::intel::kev;

    const SAMPLE: &str = r#"{"catalogVersion":"x","dateReleased":"2026-10-22T00:00:00Z","vulnerabilities":[
        {"cveID":"CVE-2021-44228","vendorProject":"Apache","product":"Log4j2","vulnerabilityName":"Apache Log4j2 RCE","dateAdded":"2021-12-10","shortDescription":"JNDI","requiredAction":"Patch","dueDate":"2021-12-24","knownRansomwareCampaignUse":"Known"},
        {"cveID":"CVE-2024-3094","vendorProject":"Tukaani","product":"XZ Utils","vulnerabilityName":"XZ Utils Embedded Malicious Code","dateAdded":"2024-04-01","shortDescription":"backdoor","requiredAction":"Patch","dueDate":"2024-04-22","knownRansomwareCampaignUse":"Unknown"},
        {"cveID":"CVE-2024-3400","vendorProject":"Palo Alto","product":"PAN-OS","vulnerabilityName":"PAN-OS Command Injection","dateAdded":"2024-04-12","shortDescription":"cmd","requiredAction":"Patch","dueDate":"2024-04-19","knownRansomwareCampaignUse":"Unknown"}]}"#;

    fn db() -> Connection {
        let c = open_memory();
        kev::store_catalog(&c, SAMPLE.as_bytes()).unwrap();
        c
    }

    #[test]
    fn id_prefixes_are_forgiving() {
        assert_eq!(id_prefix("cve-2024-3").as_deref(), Some("CVE-2024-3"));
        assert_eq!(id_prefix("2024-3").as_deref(), Some("CVE-2024-3"));
        assert_eq!(id_prefix("CVE2024").as_deref(), Some("CVE-2024"));
        assert_eq!(id_prefix("CVE").as_deref(), Some("CVE-"));
        assert_eq!(id_prefix("log4j"), None);
        assert_eq!(id_prefix("hello world"), None);
    }

    #[test]
    fn suggests_by_id_prefix_and_by_name() {
        let c = db();
        let ids = |q: &str| cve_suggestions(&c, q, 8).unwrap().into_iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids("CVE-2024"), vec!["CVE-2024-3400", "CVE-2024-3094"]);
        assert_eq!(ids("2024-30"), vec!["CVE-2024-3094"]);
        assert_eq!(ids("log4j"), vec!["CVE-2021-44228"]);
        assert_eq!(ids("palo alto"), vec!["CVE-2024-3400"]);
        assert!(ids("CVE-1999-9").is_empty());
        let s = &cve_suggestions(&c, "xz", 8).unwrap()[0];
        assert!(s.title.contains("XZ Utils") && s.detail.contains("added to the list 2024-04-01") && s.source == "Known Exploited");
    }

    #[test]
    fn merges_sources_and_handles_the_empty_query() {
        let c = db();
        inv::add_cve(&c, "CVE-2024-3094").unwrap();
        inv::add_cve(&c, "CVE-2023-1111").unwrap();
        let r = cve_suggestions(&c, "", 10).unwrap();
        assert!(r.iter().any(|s| s.id == "CVE-2023-1111" && s.source == "Your Lookups"));
        let xz = r.iter().find(|s| s.id == "CVE-2024-3094").unwrap();
        assert!(xz.source.contains("Known Exploited") && xz.source.contains("Your Lookups"), "one entry, both sources: {xz:?}");
        assert_eq!(r.iter().filter(|s| s.id == "CVE-2024-3094").count(), 1);
        assert_eq!(cve_suggestions(&c, "", 2).unwrap().len(), 2, "limit is honoured");
    }

    #[test]
    fn text_with_like_wildcards_is_literal() {
        let c = db();
        assert!(cve_suggestions(&c, "%", 8).unwrap().is_empty());
        assert!(cve_suggestions(&c, "_", 8).unwrap().is_empty());
    }
}
