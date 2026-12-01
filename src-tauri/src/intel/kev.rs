//! CISA Known Exploited Vulnerabilities (KEV) catalog: a public, keyless threat-intelligence feed.
//! Downloading the catalog sends no investigation data; CVE lookups run against the local copy.

use crate::db::now;
use crate::error::{AppError, AppResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const KEV_URL: &str = "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json";
pub const STALE_AFTER_HOURS: i64 = 12;

#[derive(Debug, Deserialize)]
struct Catalog {
    #[serde(rename = "catalogVersion")]
    catalog_version: Option<String>,
    #[serde(rename = "dateReleased")]
    date_released: Option<String>,
    vulnerabilities: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct KevStatus {
    pub entries: i64,
    pub catalog_version: Option<String>,
    pub date_released: Option<String>,
    pub synced_at: Option<String>,
    pub source_url: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct KevEntry {
    pub cve_id: String,
    pub vendor: Option<String>,
    pub product: Option<String>,
    pub name: Option<String>,
    pub date_added: Option<String>,
    pub short_description: Option<String>,
    pub required_action: Option<String>,
    pub due_date: Option<String>,
    pub ransomware_use: Option<String>,
    /// The catalog entry as CISA published it (kept as the observation's raw record, not repeated in the details).
    #[serde(skip)]
    pub raw: String,
}

fn s(v: &serde_json::Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(|x| x.trim().to_string()).filter(|x| !x.is_empty())
}

/// Replace the local catalog with freshly downloaded content. Returns the number of entries stored.
pub fn store_catalog(conn: &Connection, body: &[u8]) -> AppResult<usize> {
    let cat: Catalog = serde_json::from_slice(body).map_err(|e| AppError::Net(format!("KEV catalog is not valid JSON: {e}")))?;
    if cat.vulnerabilities.is_empty() {
        return Err(AppError::Net("KEV catalog contained no entries; keeping the previous copy".into()));
    }
    let fetched = now();
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM kev_entries", [])?;
    let mut n = 0;
    for v in &cat.vulnerabilities {
        let Some(cve) = s(v, "cveID").and_then(|c| crate::indicators::normalize_cve(&c)) else { continue };
        tx.execute(
            "INSERT OR REPLACE INTO kev_entries (cve_id, vendor, product, name, date_added, short_description, required_action,
                due_date, ransomware_use, notes, raw, fetched_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                cve,
                s(v, "vendorProject"),
                s(v, "product"),
                s(v, "vulnerabilityName"),
                s(v, "dateAdded"),
                s(v, "shortDescription"),
                s(v, "requiredAction"),
                s(v, "dueDate"),
                s(v, "knownRansomwareCampaignUse"),
                s(v, "notes"),
                v.to_string(),
                fetched
            ],
        )?;
        n += 1;
    }
    for (k, val) in
        [("kev.version", cat.catalog_version.unwrap_or_default()), ("kev.released", cat.date_released.unwrap_or_default()), ("kev.synced_at", fetched.clone())]
    {
        tx.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![k, val])?;
    }
    tx.commit()?;
    Ok(n)
}

pub fn status(conn: &Connection) -> AppResult<KevStatus> {
    let get = |k: &str| crate::settings::get(conn, k).ok().flatten().filter(|v| !v.is_empty());
    Ok(KevStatus {
        entries: conn.query_row("SELECT COUNT(*) FROM kev_entries", [], |r| r.get(0))?,
        catalog_version: get("kev.version"),
        date_released: get("kev.released"),
        synced_at: get("kev.synced_at"),
        source_url: KEV_URL,
    })
}

pub fn needs_sync(conn: &Connection) -> AppResult<bool> {
    let st = status(conn)?;
    let Some(at) = st.synced_at.and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok()) else { return Ok(true) };
    Ok(st.entries == 0 || chrono::Utc::now().signed_duration_since(at) > chrono::Duration::hours(STALE_AFTER_HOURS))
}

pub fn find(conn: &Connection, cve: &str) -> AppResult<Option<KevEntry>> {
    Ok(conn
        .query_row(
            "SELECT cve_id, vendor, product, name, date_added, short_description, required_action, due_date, ransomware_use, raw
             FROM kev_entries WHERE cve_id = ?1",
            [cve],
            |r| {
                Ok(KevEntry {
                    cve_id: r.get(0)?,
                    vendor: r.get(1)?,
                    product: r.get(2)?,
                    name: r.get(3)?,
                    date_added: r.get(4)?,
                    short_description: r.get(5)?,
                    required_action: r.get(6)?,
                    due_date: r.get(7)?,
                    ransomware_use: r.get(8)?,
                    raw: r.get(9)?,
                })
            },
        )
        .optional()?)
}

impl KevEntry {
    pub fn summary(&self) -> String {
        let mut parts =
            vec![format!("Listed in the CISA Known Exploited Vulnerabilities catalog (added {})", self.date_added.as_deref().unwrap_or("unknown date"))];
        if let Some(n) = &self.name {
            parts.push(n.clone());
        }
        if self.vendor.is_some() || self.product.is_some() {
            parts.push(format!("{} {}", self.vendor.as_deref().unwrap_or(""), self.product.as_deref().unwrap_or("")).trim().to_string());
        }
        if let Some(r) = &self.ransomware_use {
            parts.push(format!("known ransomware campaign use: {r}"));
        }
        if let Some(a) = &self.required_action {
            parts.push(format!("required action: {a}"));
        }
        if let Some(d) = &self.due_date {
            parts.push(format!("federal due date: {d}"));
        }
        parts.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    const SAMPLE: &str = r#"{"title":"CISA KEV","catalogVersion":"2026.10.22","dateReleased":"2026-10-22T14:00:00.000Z","count":2,
      "vulnerabilities":[
        {"cveID":"CVE-2021-44228","vendorProject":"Apache","product":"Log4j2","vulnerabilityName":"Apache Log4j2 RCE","dateAdded":"2021-12-10",
         "shortDescription":"JNDI features do not protect against attacker-controlled LDAP.","requiredAction":"Apply updates.","dueDate":"2021-12-24","knownRansomwareCampaignUse":"Known","notes":""},
        {"cveID":"bogus","vendorProject":"x"}
      ]}"#;

    #[test]
    fn stores_and_finds_entries() {
        let c = open_memory();
        assert!(needs_sync(&c).unwrap());
        assert_eq!(store_catalog(&c, SAMPLE.as_bytes()).unwrap(), 1, "invalid CVE ids are skipped");
        assert!(!needs_sync(&c).unwrap());
        let st = status(&c).unwrap();
        assert_eq!(st.entries, 1);
        assert_eq!(st.catalog_version.as_deref(), Some("2026.10.22"));
        let e = find(&c, "CVE-2021-44228").unwrap().unwrap();
        assert!(e.summary().contains("added 2021-12-10") && e.summary().contains("Log4j2"));
        assert!(find(&c, "CVE-2000-0001").unwrap().is_none());
    }

    #[test]
    fn bad_catalogs_keep_previous_copy() {
        let c = open_memory();
        store_catalog(&c, SAMPLE.as_bytes()).unwrap();
        assert!(store_catalog(&c, b"not json").is_err());
        assert!(store_catalog(&c, br#"{"vulnerabilities":[]}"#).is_err());
        assert_eq!(status(&c).unwrap().entries, 1);
    }
}
