//! FIRST EPSS (Exploit Prediction Scoring System): the estimated probability that a CVE is exploited in the wild
//! in the next 30 days, and how that compares with every other scored CVE. Free, no key.
//! What is sent: the CVE id, to api.first.org.
//!
//! EPSS is a model's estimate, not a report of exploitation, so it never sets a classification or moves the verdict.

use super::{outcome, persist, store_observation, LookupOutcome};
use crate::entities::NewObservation;
use crate::error::AppResult;
use crate::net::{self, FetchOptions};
use crate::state::Shared;
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

pub const EPSS_API: &str = "https://api.first.org/data/v1/epss";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Epss {
    pub cve: String,
    /// Probability of exploitation activity in the next 30 days, 0..1.
    pub score: f64,
    /// Share of scored CVEs with a lower score, 0..1.
    pub percentile: f64,
    /// The day the model scored it.
    pub date: Option<String>,
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|x: &f64| x.is_finite() && (0.0..=1.0).contains(x))
}

/// `Ok(None)` means EPSS answered but has no score for this CVE.
pub fn parse_epss(body: &[u8], cve: &str) -> Result<Option<Epss>, String> {
    let v: Value = serde_json::from_slice(body).map_err(|_| "EPSS returned a malformed (non-JSON) response".to_string())?;
    let data = v.get("data").and_then(Value::as_array).ok_or("EPSS response had no data list")?;
    let Some(d) = data.iter().find(|d| d.get("cve").and_then(Value::as_str).map(|c| c.eq_ignore_ascii_case(cve)).unwrap_or(false)) else { return Ok(None) };
    let (Some(score), Some(percentile)) = (d.get("epss").and_then(num), d.get("percentile").and_then(num)) else {
        return Err("EPSS answered without a valid score".into());
    };
    Ok(Some(Epss {
        cve: cve.to_ascii_uppercase(),
        score,
        percentile,
        date: d.get("date").and_then(Value::as_str).filter(|s| s.len() <= 10).map(str::to_string),
    }))
}

/// 0.944 → "94.4%". Values that would round to 100% or 0% keep two decimals and are rounded away from that end,
/// so a near-certain estimate never reads as a flat 100%.
pub fn pct(x: f64) -> String {
    let v = x * 100.0;
    if (99.95..100.0).contains(&v) {
        format!("{:.2}%", ((v * 100.0).floor() / 100.0).min(99.99))
    } else if v > 0.0 && v < 0.05 {
        format!("{:.2}%", ((v * 100.0).ceil() / 100.0).max(0.01))
    } else {
        format!("{v:.1}%")
    }
}

impl Epss {
    pub fn summary(&self) -> String {
        format!(
            "EPSS estimates a {} chance of exploitation activity in the next 30 days (higher than {} of scored CVEs){}",
            pct(self.score),
            pct(self.percentile),
            self.date.as_ref().map(|d| format!("; scored {d}")).unwrap_or_default()
        )
    }
}

pub async fn lookup_epss(shared: &Arc<Shared>, entity_id: i64, cve: &str) -> AppResult<LookupOutcome> {
    let opts = FetchOptions { max_bytes: 256 * 1024, accept: Some("application/json"), ..Default::default() };
    let o = match net::fetch(&shared.http, &format!("{EPSS_API}?cve={cve}"), &opts).await {
        Err(e) => outcome("epss", "error", format!("EPSS lookup failed: {e}"), 0),
        Ok(f) => match parse_epss(&f.body, cve) {
            Err(m) => outcome("epss", "error", m, 0),
            Ok(None) => outcome("epss", "empty", "EPSS has no score for this CVE (it may be new, reserved or rejected).", 0),
            Ok(Some(e)) => {
                let db = shared.db()?;
                let stored = store_observation(
                    &db,
                    NewObservation {
                        entity_id,
                        source_key: "epss",
                        kind: "exploit_prediction",
                        summary: e.summary(),
                        normalized_value: Some(e.cve.clone()),
                        reported_classification: None,
                        reported_confidence: None,
                        observed_at: e.date.as_ref().map(|d| format!("{d}T00:00:00Z")),
                        source_ref: Some(format!("https://www.first.org/epss/?cve={}", e.cve)),
                        raw: None,
                        details: serde_json::to_value(&e).ok(),
                    },
                )?;
                outcome("epss", "ok", format!("EPSS score {}", pct(e.score)), stored.added as usize)
            }
        },
    };
    persist(&*shared.db()?, entity_id, "epss", &o);
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scores_and_rejects_nonsense() {
        let body = br#"{"status":"OK","total":1,"data":[{"cve":"CVE-2021-44228","epss":"0.944870000","percentile":"0.999960000","date":"2026-11-06"}]}"#;
        let e = parse_epss(body, "cve-2021-44228").unwrap().unwrap();
        assert!((e.score - 0.94487).abs() < 1e-9 && (e.percentile - 0.99996).abs() < 1e-9);
        assert_eq!(e.date.as_deref(), Some("2026-11-06"));
        assert!(e.summary().starts_with("EPSS estimates a 94.5% chance"));
        assert!(e.summary().contains("higher than 99.99% of scored"), "a 99.996th percentile is not shown as a flat 100%");
        assert_eq!((pct(0.99999), pct(0.00001), pct(0.5), pct(1.0)), ("99.99%".into(), "0.01%".into(), "50.0%".into(), "100.0%".into()));
        assert_eq!(parse_epss(br#"{"status":"OK","data":[]}"#, "CVE-2099-0001").unwrap(), None);
        assert!(parse_epss(br#"{"data":[{"cve":"CVE-1","epss":"7","percentile":"0.5"}]}"#, "CVE-1").is_err(), "a probability above 1 is refused");
        assert!(parse_epss(b"nope", "CVE-1").is_err());
    }
}
