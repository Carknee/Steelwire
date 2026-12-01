//! Looked-up CVEs (stored in the `entities` table), what each source reported about them (observations) and the
//! record of every lookup. Values of other kinds from earlier versions stay in the database untouched, but nothing
//! here lists, shows or looks them up.

use crate::db::{now, source_id};
use crate::error::{AppError, AppResult};
use crate::indicators;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Entity {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
    pub original: String,
    pub created_at: String,
    pub observation_count: i64,
    /// When you last looked it up.
    pub last_investigated_at: Option<String>,
}

/// One line of lookup history: the CVE and the two facts that matter most at a glance.
#[derive(Debug, Clone, Serialize)]
pub struct HistoryItem {
    pub id: i64,
    pub value: String,
    pub last_investigated_at: String,
    /// Listed in CISA's known-exploited catalog.
    pub exploited: bool,
    /// The headline CVSS score and its severity word, when NVD has scored it.
    pub score: Option<f64>,
    pub severity: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Observation {
    pub id: i64,
    pub entity_id: i64,
    pub source_key: String,
    pub source_name: String,
    pub kind: String,
    pub summary: String,
    pub normalized_value: Option<String>,
    pub reported_classification: Option<String>,
    pub observed_at: Option<String>,
    pub imported_at: String,
    pub source_ref: Option<String>,
    pub raw: Option<String>,
    /// Structured, validated facts from the source (one shape per source; see the frontend's CVE panels).
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LookupRecord {
    pub id: i64,
    pub source_key: String,
    pub source_name: String,
    pub status: String,
    pub message: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct EntityDetail {
    pub entity: Entity,
    pub observations: Vec<Observation>,
    pub lookups: Vec<LookupRecord>,
    /// The first Relevant to Me item the CVE's vendor, product or description names, if any.
    pub relevant_to: Option<String>,
}

pub struct NewObservation<'a> {
    pub entity_id: i64,
    pub source_key: &'a str,
    pub kind: &'a str,
    pub summary: String,
    pub normalized_value: Option<String>,
    pub reported_classification: Option<String>,
    pub reported_confidence: Option<i64>,
    pub observed_at: Option<String>,
    pub source_ref: Option<String>,
    pub raw: Option<String>,
    pub details: Option<serde_json::Value>,
}

// ---------- entities ----------

const ENTITY_SELECT: &str = "SELECT e.id, e.type, e.value, e.original, e.created_at,
        (SELECT COUNT(*) FROM observations o WHERE o.entity_id = e.id), e.last_investigated_at
     FROM entities e";

fn row_to_entity(r: &rusqlite::Row) -> rusqlite::Result<Entity> {
    Ok(Entity {
        id: r.get(0)?,
        kind: r.get(1)?,
        value: r.get(2)?,
        original: r.get(3)?,
        created_at: r.get(4)?,
        observation_count: r.get(5)?,
        last_investigated_at: r.get(6)?,
    })
}

/// A looked-up CVE by id. Values of other kinds from earlier versions are not found.
pub fn get_entity_row(conn: &Connection, id: i64) -> AppResult<Entity> {
    conn.query_row(&format!("{ENTITY_SELECT} WHERE e.id = ?1"), [id], row_to_entity)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Lookup {id} not found")))
}

/// Insert the entity if it is new; returns its id. `original` is only stored on first insert.
pub fn upsert_entity(conn: &Connection, kind: &str, value: &str, original: &str) -> AppResult<i64> {
    conn.execute("INSERT OR IGNORE INTO entities (type, value, original, created_at) VALUES (?1, ?2, ?3, ?4)", params![kind, value, original, now()])?;
    Ok(conn.query_row("SELECT id FROM entities WHERE type = ?1 AND value = ?2", params![kind, value], |r| r.get(0))?)
}

/// Validate and normalize a CVE id, and create its record if it is new.
pub fn add_cve(conn: &Connection, raw: &str) -> AppResult<Entity> {
    let cve = indicators::parse_cve(raw)?;
    let entity_id = upsert_entity(conn, "cve", &cve, raw.trim())?;
    get_entity_row(conn, entity_id)
}

/// Record that you looked this CVE up now (it then shows in history).
pub fn mark_investigated(conn: &Connection, entity_id: i64) -> AppResult<()> {
    conn.execute("UPDATE entities SET last_investigated_at = ?1 WHERE id = ?2", params![now(), entity_id])?;
    Ok(())
}

/// The headline CVSS score from stored NVD details: the newest CVSS version, NVD's own score first.
fn headline_cvss(details: &serde_json::Value) -> Option<(f64, String)> {
    let metrics = details.get("metrics")?.as_array()?;
    let newest = metrics.first()?.get("version")?.as_str()?;
    let same: Vec<&serde_json::Value> = metrics.iter().filter(|m| m.get("version").and_then(|v| v.as_str()) == Some(newest)).collect();
    let m = same.iter().find(|m| m.get("kind").and_then(|k| k.as_str()) == Some("Primary")).or(same.first())?;
    Some((m.get("score")?.as_f64()?, m.get("severity")?.as_str()?.to_string()))
}

/// The CVEs you looked up, most recent first, each with whether it is known-exploited and its severity.
pub fn history(conn: &Connection, limit: i64) -> AppResult<Vec<HistoryItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, value, last_investigated_at FROM entities WHERE type = 'cve' AND last_investigated_at IS NOT NULL
         ORDER BY last_investigated_at DESC, id DESC LIMIT ?1",
    )?;
    let rows: Vec<(i64, String, String)> = stmt.query_map([limit.clamp(1, 200)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, value, last) in rows {
        let obs = observations_for(conn, id)?;
        let exploited = obs.iter().any(|o| o.source_key == "cisa_kev");
        let cvss = obs.iter().find(|o| o.source_key == "nvd").and_then(|o| o.details.as_ref()).and_then(headline_cvss);
        out.push(HistoryItem { id, value, last_investigated_at: last, exploited, score: cvss.as_ref().map(|c| c.0), severity: cvss.map(|c| c.1) });
    }
    Ok(out)
}

/// Forget every looked-up value and everything stored about it (results and the lookup log), including values of
/// other kinds kept from earlier versions. News, settings and keys are untouched. Returns how many were removed.
pub fn clear_all(conn: &Connection) -> AppResult<usize> {
    Ok(conn.execute("DELETE FROM entities", [])?)
}

/// How many CVEs you have looked up.
pub fn count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM entities WHERE type = 'cve' AND last_investigated_at IS NOT NULL", [], |r| r.get(0))?)
}

/// Remove a lookup and everything stored about it (observations and the lookup log cascade).
pub fn delete_entity(conn: &Connection, entity_id: i64) -> AppResult<()> {
    let n = conn.execute("DELETE FROM entities WHERE id = ?1 AND type = 'cve'", [entity_id])?;
    if n == 0 {
        return Err(AppError::NotFound(format!("Lookup {entity_id} not found")));
    }
    Ok(())
}

/// Text that names what a CVE affects, for matching against the Relevant to Me list: CISA's vendor, product and name,
/// NVD's description and its affected vendors and products (stored like "windows_11", so underscores become spaces).
fn affected_text(observations: &[Observation]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for o in observations {
        let Some(d) = &o.details else { continue };
        let s = |k: &str| d.get(k).and_then(|v| v.as_str()).map(str::to_string);
        match o.source_key.as_str() {
            "cisa_kev" => parts.extend([s("vendor"), s("product"), s("name")].into_iter().flatten()),
            "nvd" => {
                parts.extend(s("description"));
                for a in d.get("affected").and_then(|a| a.as_array()).into_iter().flatten() {
                    for k in ["vendor", "product"] {
                        if let Some(v) = a.get(k).and_then(|v| v.as_str()) {
                            parts.push(v.replace('_', " "));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    parts.join(" | ")
}

pub fn get_entity(conn: &Connection, id: i64) -> AppResult<EntityDetail> {
    let entity = get_entity_row(conn, id)?;
    if entity.kind != "cve" {
        return Err(AppError::NotFound(format!("Lookup {id} not found")));
    }
    let observations = observations_for(conn, id)?;
    let mut stmt = conn.prepare(
        "SELECT l.id, s.key, s.name, l.status, l.message, l.created_at FROM lookup_history l
         JOIN sources s ON s.id = l.source_id WHERE l.entity_id = ?1 ORDER BY l.created_at DESC, l.id DESC LIMIT 20",
    )?;
    let lookups = stmt
        .query_map([id], |r| {
            Ok(LookupRecord { id: r.get(0)?, source_key: r.get(1)?, source_name: r.get(2)?, status: r.get(3)?, message: r.get(4)?, created_at: r.get(5)? })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let watch = crate::settings::load(conn)?.watchlist;
    let relevant_to = if watch.is_empty() { None } else { crate::ai::keyword_match(&watch, &affected_text(&observations)) };
    Ok(EntityDetail { entity, observations, lookups, relevant_to })
}

// ---------- observations / lookups ----------

pub fn add_observation(conn: &Connection, o: NewObservation) -> AppResult<i64> {
    let sid = source_id(conn, o.source_key)?;
    conn.execute(
        "INSERT INTO observations (entity_id, source_id, kind, summary, normalized_value, reported_classification,
            reported_confidence, observed_at, imported_at, source_ref, raw, details)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            o.entity_id,
            sid,
            o.kind,
            o.summary,
            o.normalized_value,
            o.reported_classification,
            o.reported_confidence,
            o.observed_at,
            now(),
            o.source_ref,
            o.raw,
            o.details.as_ref().map(|d| d.to_string()),
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn observations_for(conn: &Connection, entity_id: i64) -> AppResult<Vec<Observation>> {
    let mut stmt = conn.prepare(
        "SELECT o.id, o.entity_id, s.key, s.name, o.kind, o.summary, o.normalized_value, o.reported_classification,
                o.observed_at, o.imported_at, o.source_ref, o.raw, o.details
         FROM observations o JOIN sources s ON s.id = o.source_id
         WHERE o.entity_id = ?1 ORDER BY o.imported_at DESC, o.id DESC",
    )?;
    let rows = stmt
        .query_map([entity_id], |r| {
            Ok(Observation {
                id: r.get(0)?,
                entity_id: r.get(1)?,
                source_key: r.get(2)?,
                source_name: r.get(3)?,
                kind: r.get(4)?,
                summary: r.get(5)?,
                normalized_value: r.get(6)?,
                reported_classification: r.get(7)?,
                observed_at: r.get(8)?,
                imported_at: r.get(9)?,
                source_ref: r.get(10)?,
                raw: r.get(11)?,
                details: r.get::<_, Option<String>>(12)?.and_then(|d| serde_json::from_str(&d).ok()),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn record_lookup(conn: &Connection, entity_id: i64, source_key: &str, status: &str, message: &str) -> AppResult<()> {
    let sid = source_id(conn, source_key)?;
    conn.execute(
        "INSERT INTO lookup_history (entity_id, source_id, status, message, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![entity_id, sid, status, message, now()],
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn test_observation<'a>(entity_id: i64, source_key: &'a str, kind: &'a str, details: serde_json::Value) -> NewObservation<'a> {
    NewObservation {
        entity_id,
        source_key,
        kind,
        summary: format!("{source_key} record"),
        normalized_value: None,
        reported_classification: None,
        reported_confidence: None,
        observed_at: None,
        source_ref: None,
        raw: None,
        details: Some(details),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use serde_json::json;

    #[test]
    fn cves_dedupe_keep_what_was_typed_and_refuse_anything_else() {
        let c = open_memory();
        let a = add_cve(&c, "cve-2024-3094").unwrap();
        let b = add_cve(&c, "CVE-2024-3094").unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!((a.kind.as_str(), a.value.as_str(), a.original.as_str()), ("cve", "CVE-2024-3094", "cve-2024-3094"));
        for bad in ["example.com", "8.8.8.8", "not a cve"] {
            assert!(add_cve(&c, bad).is_err(), "{bad} is refused");
        }
    }

    #[test]
    fn deleting_a_lookup_removes_everything_stored_about_it() {
        let c = open_memory();
        let a = add_cve(&c, "CVE-2024-3094").unwrap();
        add_observation(&c, test_observation(a.id, "nvd", "vulnerability_record", json!({}))).unwrap();
        record_lookup(&c, a.id, "nvd", "ok", "found").unwrap();
        let d = get_entity(&c, a.id).unwrap();
        assert_eq!((d.observations.len(), d.lookups.len()), (1, 1));
        delete_entity(&c, a.id).unwrap();
        assert!(get_entity(&c, a.id).is_err());
        let left: i64 = c.query_row("SELECT (SELECT COUNT(*) FROM observations) + (SELECT COUNT(*) FROM lookup_history)", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
        assert!(delete_entity(&c, a.id).is_err());
    }

    #[test]
    fn history_shows_cves_with_exploitation_and_severity_and_hides_older_kinds() {
        let c = open_memory();
        let old = upsert_entity(&c, "domain", "example.com", "example.com").unwrap(); // from an earlier version
        mark_investigated(&c, old).unwrap();
        let a = add_cve(&c, "CVE-2021-44228").unwrap();
        let b = add_cve(&c, "CVE-2024-3094").unwrap();
        mark_investigated(&c, a.id).unwrap();
        c.execute("UPDATE entities SET last_investigated_at = '2020-01-01T00:00:00Z' WHERE id = ?1", [a.id]).unwrap();
        mark_investigated(&c, b.id).unwrap();
        add_observation(&c, test_observation(a.id, "cisa_kev", "threat_report", json!({"cve_id": "CVE-2021-44228"}))).unwrap();
        add_observation(
            &c,
            test_observation(
                a.id,
                "nvd",
                "vulnerability_record",
                json!({"metrics": [{"version": "3.1", "score": 9.0, "severity": "CRITICAL", "kind": "Secondary"}, {"version": "3.1", "score": 10.0, "severity": "CRITICAL", "kind": "Primary"}, {"version": "2.0", "score": 9.3, "severity": "HIGH", "kind": "Primary"}]}),
            ),
        )
        .unwrap();
        let h = history(&c, 10).unwrap();
        assert_eq!(h.iter().map(|x| x.value.as_str()).collect::<Vec<_>>(), vec!["CVE-2024-3094", "CVE-2021-44228"]);
        assert!(!h[0].exploited && h[0].score.is_none());
        assert!(h[1].exploited);
        assert_eq!((h[1].score, h[1].severity.as_deref()), (Some(10.0), Some("CRITICAL")), "NVD's own score in the newest version");
        assert_eq!(count(&c).unwrap(), 2);
        assert!(get_entity(&c, old).is_err(), "an older kind of value is not shown");
        assert!(delete_entity(&c, old).is_err());
        assert_eq!(clear_all(&c).unwrap(), 3, "clearing removes everything, older kinds included");
        assert!(history(&c, 10).unwrap().is_empty());
    }

    #[test]
    fn a_cve_is_relevant_when_its_product_is_on_your_list() {
        let c = open_memory();
        let a = add_cve(&c, "CVE-2024-21762").unwrap();
        add_observation(
            &c,
            test_observation(
                a.id,
                "nvd",
                "vulnerability_record",
                json!({"description": "An out-of-bounds write.", "affected": [{"vendor": "fortinet", "product": "fortios"}]}),
            ),
        )
        .unwrap();
        assert_eq!(get_entity(&c, a.id).unwrap().relevant_to, None, "no list, no badge");
        let mut ch = std::collections::BTreeMap::new();
        ch.insert(crate::settings::WATCHLIST.to_string(), "Chrome\nFortinet".to_string());
        crate::settings::update(&c, &ch).unwrap();
        assert_eq!(get_entity(&c, a.id).unwrap().relevant_to.as_deref(), Some("Fortinet"));
        let b = add_cve(&c, "CVE-2024-0001").unwrap();
        add_observation(
            &c,
            test_observation(b.id, "cisa_kev", "threat_report", json!({"vendor": "Microsoft", "product": "Windows 11", "name": "Windows 11 flaw"})),
        )
        .unwrap();
        ch.insert(crate::settings::WATCHLIST.to_string(), "Windows 11".to_string());
        crate::settings::update(&c, &ch).unwrap();
        assert_eq!(get_entity(&c, b.id).unwrap().relevant_to.as_deref(), Some("Windows 11"));
        assert_eq!(get_entity(&c, a.id).unwrap().relevant_to, None);
    }
}
