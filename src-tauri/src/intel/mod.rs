//! The three CVE sources: CISA KEV (a public list matched on this computer), NIST NVD and FIRST EPSS. Each lookup is
//! something you asked for and ends in a clear ok / empty / error outcome that is kept in `lookup_history`; nothing is
//! silently dropped. Network calls run outside database locks, then one short write stores the result.

pub mod clean;
pub mod kev;
pub mod nvd;
pub mod suggest;
pub mod vuln;

use crate::entities::{self as inv, NewObservation};
use crate::error::{invalid, AppError, AppResult};
use crate::net::{self, FetchOptions, NetError};
use crate::secrets;
use crate::state::Shared;
use rusqlite::Connection;
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Serialize, Clone)]
pub struct LookupOutcome {
    pub source: String,
    /// ok | empty | error
    pub status: String,
    pub message: String,
    pub observations_added: usize,
}

pub(crate) fn outcome(source: &str, status: &str, message: impl Into<String>, added: usize) -> LookupOutcome {
    LookupOutcome { source: source.into(), status: status.into(), message: message.into(), observations_added: added }
}

/// Record the outcome in the lookup log.
pub(crate) fn persist(conn: &Connection, entity_id: i64, source_key: &str, o: &LookupOutcome) {
    let _ = inv::record_lookup(conn, entity_id, source_key, &o.status, &o.message);
}

/// The result of storing an observation: whether it was new.
pub(crate) struct Stored {
    pub added: bool,
}

/// Store an observation unless an identical one (same source, kind, summary and structured details) already exists.
pub(crate) fn store_observation(conn: &Connection, o: NewObservation) -> AppResult<Stored> {
    let details = o.details.as_ref().map(|d| d.to_string());
    let existing: Option<i64> = conn
        .query_row(
            "SELECT o.id FROM observations o JOIN sources s ON s.id = o.source_id
             WHERE o.entity_id = ?1 AND s.key = ?2 AND o.kind = ?3 AND o.summary = ?4 AND IFNULL(o.details, '') = IFNULL(?5, '')
             ORDER BY o.id DESC LIMIT 1",
            rusqlite::params![o.entity_id, o.source_key, o.kind, o.summary, details],
            |r| r.get(0),
        )
        .ok();
    if existing.is_some() {
        return Ok(Stored { added: false });
    }
    inv::add_observation(conn, o)?;
    Ok(Stored { added: true })
}

/// Look a CVE up in all three sources at once.
pub async fn lookup_cve(shared: &Arc<Shared>, entity_id: i64) -> AppResult<Vec<LookupOutcome>> {
    let entity = {
        let db = shared.db()?;
        let e = inv::get_entity_row(&db, entity_id)?;
        if e.kind != "cve" {
            return invalid("Only CVEs can be looked up");
        }
        inv::mark_investigated(&db, entity_id)?;
        e
    };
    let v = entity.value;
    let (k, n, e) = tokio::join!(lookup_kev(shared, entity_id, &v), lookup_nvd(shared, entity_id, &v), vuln::lookup_epss(shared, entity_id, &v));
    Ok(vec![k?, n?, e?])
}

async fn lookup_kev(shared: &Arc<Shared>, entity_id: i64, cve: &str) -> AppResult<LookupOutcome> {
    let needs = kev::needs_sync(&*shared.db()?)?;
    let mut sync_note = String::new();
    if needs {
        if let Err(e) = sync_kev(shared).await {
            // Fall back to the previous local copy if there is one, but say so.
            if kev::status(&*shared.db()?)?.entries == 0 {
                let o = outcome("cisa_kev", "error", format!("Could not download the KEV catalog: {e}"), 0);
                persist(&*shared.db()?, entity_id, "cisa_kev", &o);
                return Ok(o);
            }
            sync_note = format!(" (catalog refresh failed: {e}; using the previously downloaded copy)");
        }
    }
    let db = shared.db()?;
    let st = kev::status(&db)?;
    let o = match kev::find(&db, cve)? {
        Some(e) => {
            let summary = e.summary();
            let added = store_observation(
                &db,
                NewObservation {
                    entity_id,
                    source_key: "cisa_kev",
                    kind: "threat_report",
                    summary,
                    normalized_value: Some(e.cve_id.clone()),
                    reported_classification: Some("known_exploited".into()),
                    reported_confidence: None,
                    observed_at: e.date_added.as_ref().map(|d| format!("{d}T00:00:00Z")),
                    source_ref: Some(kev::KEV_URL.into()),
                    raw: Some(e.raw.clone()),
                    details: serde_json::to_value(&e).ok(),
                },
            )?
            .added as usize;
            outcome("cisa_kev", "ok", format!("Listed in CISA KEV (catalog {}){sync_note}", st.catalog_version.as_deref().unwrap_or("unknown")), added)
        }
        None => outcome(
            "cisa_kev",
            "empty",
            format!("Not listed in CISA KEV (catalog {}, {} entries).{sync_note}", st.catalog_version.as_deref().unwrap_or("unknown"), st.entries),
            0,
        ),
    };
    persist(&db, entity_id, "cisa_kev", &o);
    Ok(o)
}

pub async fn sync_kev(shared: &Arc<Shared>) -> AppResult<usize> {
    let f = net::fetch(&shared.http, kev::KEV_URL, &FetchOptions { max_bytes: net::API_MAX_BYTES, accept: Some("application/json"), ..Default::default() })
        .await
        .map_err(|e| AppError::Net(e.to_string()))?;
    kev::store_catalog(&*shared.db()?, &f.body)
}

/// An NVD failure in words a person can act on.
fn nvd_error(e: &NetError, has_key: bool) -> String {
    match e {
        NetError::Status(c @ (403 | 429)) => format!(
            "NVD rate limit reached (HTTP {c}). {}",
            if has_key {
                "Wait a little and retry."
            } else {
                "Add a free NVD API key in Settings › CVE Data for a higher limit, or retry in about 30 seconds."
            }
        ),
        NetError::Status(c @ 502..=504) => format!("NVD is currently unavailable (HTTP {c}). Try again later."),
        other => format!("NVD lookup failed: {other}"),
    }
}

async fn lookup_nvd(shared: &Arc<Shared>, entity_id: i64, cve: &str) -> AppResult<LookupOutcome> {
    let key = shared.secrets.get(secrets::NVD);
    let mut opts = FetchOptions { max_bytes: 4 * 1024 * 1024, accept: Some("application/json"), ..Default::default() };
    if let Some(k) = &key {
        opts.headers.push(("apiKey", k.clone()));
    }
    let o = match net::fetch(&shared.http, &format!("{}?cveId={cve}", nvd::API), &opts).await {
        Err(e) => outcome("nvd", "error", nvd_error(&e, key.is_some()), 0),
        Ok(f) => match nvd::parse(&f.body, cve) {
            Err(m) => outcome("nvd", "error", m, 0),
            Ok(None) => outcome("nvd", "empty", "NVD has no record for this CVE id (it may be reserved, rejected or very new).", 0),
            Ok(Some(rec)) => {
                let db = shared.db()?;
                let summary = rec.summary();
                // identical summary *and* details are not stored twice; an updated record is
                let added = store_observation(
                    &db,
                    NewObservation {
                        entity_id,
                        source_key: "nvd",
                        kind: "vulnerability_record",
                        summary,
                        normalized_value: Some(rec.id.clone()),
                        reported_classification: None,
                        reported_confidence: None,
                        observed_at: rec.last_modified.clone(),
                        source_ref: Some(format!("https://nvd.nist.gov/vuln/detail/{}", rec.id)),
                        raw: None,
                        details: serde_json::to_value(&rec.details).ok(),
                    },
                )?
                .added as usize;
                outcome("nvd", "ok", "NVD record retrieved", added)
            }
        },
    };
    persist(&*shared.db()?, entity_id, "nvd", &o);
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use serde_json::json;

    /// Live network check: cargo test live_ --lib -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "uses the network"]
    async fn live_cve_lookups() {
        let shared = Arc::new(Shared::new(open_memory(), net::build_client().unwrap()));
        let (log4j, nokev) = {
            let db = shared.db().unwrap();
            (inv::add_cve(&db, "CVE-2021-44228").unwrap().id, inv::add_cve(&db, "CVE-2015-0001").unwrap().id)
        };
        for id in [log4j, nokev] {
            for o in lookup_cve(&shared, id).await.unwrap() {
                println!("{id}: {} -> {} ({} new): {}", o.source, o.status, o.observations_added, o.message);
            }
        }
        let db = shared.db().unwrap();
        let d = inv::get_entity(&db, log4j).unwrap();
        let kev = d.observations.iter().find(|o| o.source_key == "cisa_kev").expect("KEV observation");
        assert!(kev.details.as_ref().unwrap()["required_action"].is_string());
        let epss = d.observations.iter().find(|o| o.source_key == "epss").expect("EPSS score");
        assert!(epss.details.as_ref().unwrap()["score"].as_f64().unwrap() > 0.5, "Log4Shell has a very high EPSS score");
        assert!(!inv::get_entity(&db, nokev).unwrap().observations.iter().any(|o| o.source_key == "cisa_kev"));
    }

    #[test]
    fn identical_records_are_stored_once_and_failures_are_logged() {
        let c = open_memory();
        let e = inv::add_cve(&c, "CVE-2024-3094").unwrap();
        let store = |details: serde_json::Value| {
            store_observation(
                &c,
                NewObservation {
                    entity_id: e.id,
                    source_key: "nvd",
                    kind: "vulnerability_record",
                    summary: "record".into(),
                    normalized_value: None,
                    reported_classification: None,
                    reported_confidence: None,
                    observed_at: None,
                    source_ref: None,
                    raw: None,
                    details: Some(details),
                },
            )
            .unwrap()
            .added
        };
        assert!(store(json!({"metrics": []})));
        assert!(!store(json!({"metrics": []})), "identical data is not re-stored");
        assert!(store(json!({"metrics": [], "status": "Modified"})), "an updated record is new");

        persist(&c, e.id, "epss", &outcome("epss", "error", "EPSS lookup failed: timed out", 0));
        let d = inv::get_entity(&c, e.id).unwrap();
        assert_eq!((d.lookups[0].status.as_str(), d.lookups[0].source_key.as_str()), ("error", "epss"), "a failure is logged as a failure");
    }

    #[test]
    fn nvd_errors_say_what_to_do() {
        assert!(nvd_error(&NetError::Status(403), false).contains("API key"));
        assert!(nvd_error(&NetError::Status(429), true).contains("Wait"));
        assert!(nvd_error(&NetError::Status(503), false).contains("unavailable"));
    }

    #[tokio::test]
    async fn only_cves_can_be_looked_up() {
        let shared = Arc::new(Shared::new(open_memory(), net::build_client().unwrap()));
        let id = {
            let db = shared.db().unwrap();
            inv::upsert_entity(&db, "domain", "example.com", "example.com").unwrap()
        };
        assert!(lookup_cve(&shared, id).await.is_err(), "values from earlier versions are never sent anywhere");
    }
}
