//! NIST National Vulnerability Database (CVE API 2.0). Keyless; an optional API key raises the rate limit.
//! What is sent: the CVE id being looked up, to services.nvd.nist.gov.

use super::clean;
use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use serde::Serialize;
use serde_json::Value;

pub const API: &str = "https://services.nvd.nist.gov/rest/json/cves/2.0";

/// One CVSS score as NVD lists it (NVD's own and, where present, the CVE numbering authority's).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Cvss {
    pub version: String,
    pub score: f64,
    pub severity: String,
    pub vector: String,
    /// "Primary" (NVD) or "Secondary" (the CVE numbering authority).
    pub kind: Option<String>,
    /// Who scored it.
    pub source: Option<String>,
}

/// A vulnerable product and, when NVD gives them, the affected version range.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Affected {
    pub vendor: String,
    pub product: String,
    /// The exact version in the CPE, when it is not a wildcard.
    pub version: Option<String>,
    pub from_including: Option<String>,
    pub from_excluding: Option<String>,
    pub to_including: Option<String>,
    pub to_excluding: Option<String>,
}

/// A reference link (advisory, patch, exploit write-up…) with NVD's tags for it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Reference {
    pub url: String,
    pub tags: Vec<String>,
}

/// Everything structured about the record, stored with the observation.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct NvdDetails {
    pub id: String,
    pub status: Option<String>,
    pub published: Option<String>,
    pub last_modified: Option<String>,
    pub description: String,
    pub metrics: Vec<Cvss>,
    pub cwes: Vec<String>,
    pub affected: Vec<Affected>,
    pub affected_total: usize,
    pub references: Vec<Reference>,
    pub references_total: usize,
    /// CISA's KEV fields as NVD mirrors them, when the CVE is in the catalog.
    pub cisa_exploit_added: Option<String>,
    pub cisa_required_action: Option<String>,
    pub cisa_action_due: Option<String>,
}

const MAX_AFFECTED: usize = 40;
const MAX_REFERENCES: usize = 30;

#[derive(Debug, PartialEq)]
pub struct NvdRecord {
    pub id: String,
    pub status: Option<String>,
    pub published: Option<String>,
    pub last_modified: Option<String>,
    pub description: String,
    /// (version, base score, severity, vector)
    pub cvss: Option<(String, f64, String, String)>,
    pub cwes: Vec<String>,
    pub products: Vec<String>,
    pub details: NvdDetails,
}

/// NVD timestamps have no zone and are UTC.
pub fn to_rfc3339(s: &str) -> Option<String> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()
        .map(|n| DateTime::<Utc>::from_naive_utc_and_offset(n, Utc).to_rfc3339_opts(SecondsFormat::Secs, true))
}

fn day(s: &Option<String>) -> String {
    s.as_deref().map(|d| d.chars().take(10).collect()).unwrap_or_else(|| "unknown".into())
}

/// `Ok(None)` means NVD answered but has no such CVE.
pub fn parse(body: &[u8], cve: &str) -> Result<Option<NvdRecord>, String> {
    let v: Value = serde_json::from_slice(body).map_err(|_| "NVD returned a malformed (non-JSON) response".to_string())?;
    let items = v.get("vulnerabilities").and_then(Value::as_array).ok_or("NVD response did not contain a vulnerabilities list")?;
    let Some(c) = items.iter().filter_map(|i| i.get("cve")).find(|c| c.get("id").and_then(Value::as_str).map(|s| s.eq_ignore_ascii_case(cve)).unwrap_or(false))
    else {
        return Ok(None);
    };
    let description = c
        .get("descriptions")
        .and_then(Value::as_array)
        .and_then(|d| d.iter().find(|x| x.get("lang").and_then(Value::as_str) == Some("en")))
        .and_then(|d| d.get("value").and_then(Value::as_str))
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let mut metrics: Vec<Cvss> = Vec::new();
    if let Some(m) = c.get("metrics") {
        for key in ["cvssMetricV40", "cvssMetricV31", "cvssMetricV30", "cvssMetricV2"] {
            for entry in m.get(key).and_then(Value::as_array).into_iter().flatten().take(4) {
                let d = entry.get("cvssData");
                let score = d.and_then(|d| d.get("baseScore")).and_then(Value::as_f64).filter(|s| (0.0..=10.0).contains(s));
                let sev = d.and_then(|d| d.get("baseSeverity")).or_else(|| entry.get("baseSeverity")).and_then(Value::as_str).and_then(|s| clean::text(s, 20));
                if let (Some(score), Some(severity)) = (score, sev) {
                    metrics.push(Cvss {
                        version: d.and_then(|d| clean::field(d, "version", 8)).unwrap_or_else(|| "?".into()),
                        score,
                        severity,
                        vector: d.and_then(|d| clean::field(d, "vectorString", 200)).unwrap_or_default(),
                        kind: clean::field(entry, "type", 20),
                        source: clean::field(entry, "source", 120),
                    });
                }
            }
        }
    }
    let mut cvss = None;
    if let Some(m) = c.get("metrics") {
        for key in ["cvssMetricV40", "cvssMetricV31", "cvssMetricV30", "cvssMetricV2"] {
            if let Some(first) = m.get(key).and_then(Value::as_array).and_then(|a| a.first()) {
                let d = first.get("cvssData");
                let score = d.and_then(|d| d.get("baseScore")).and_then(Value::as_f64);
                let sev = d.and_then(|d| d.get("baseSeverity")).or_else(|| first.get("baseSeverity")).and_then(Value::as_str);
                if let (Some(score), Some(sev)) = (score, sev) {
                    let ver = d.and_then(|d| d.get("version")).and_then(Value::as_str).unwrap_or("?");
                    let vec = d.and_then(|d| d.get("vectorString")).and_then(Value::as_str).unwrap_or("");
                    cvss = Some((ver.to_string(), score, sev.to_string(), vec.to_string()));
                    break;
                }
            }
        }
    }
    let mut cwes: Vec<String> = Vec::new();
    for w in c.get("weaknesses").and_then(Value::as_array).into_iter().flatten() {
        for d in w.get("description").and_then(Value::as_array).into_iter().flatten() {
            if let Some(s) = d.get("value").and_then(Value::as_str) {
                if s.starts_with("CWE-") && !cwes.contains(&s.to_string()) {
                    cwes.push(s.to_string());
                }
            }
        }
    }
    let mut products: Vec<String> = Vec::new();
    let mut affected: Vec<Affected> = Vec::new();
    let mut affected_total = 0;
    for cfg in c.get("configurations").and_then(Value::as_array).into_iter().flatten() {
        for n in cfg.get("nodes").and_then(Value::as_array).into_iter().flatten() {
            for m in n.get("cpeMatch").and_then(Value::as_array).into_iter().flatten() {
                if m.get("vulnerable").and_then(Value::as_bool) == Some(false) {
                    continue;
                }
                let parts: Vec<&str> = m.get("criteria").and_then(Value::as_str).unwrap_or("").split(':').collect();
                if parts.len() > 4 && parts[0] == "cpe" {
                    let p = format!("{} {}", parts[3], parts[4]);
                    if !products.contains(&p) && products.len() < 8 {
                        products.push(p);
                    }
                    let opt = |k: &str| clean::field(m, k, 60);
                    let a = Affected {
                        vendor: clean::text(parts[3], 80).unwrap_or_default(),
                        product: clean::text(parts[4], 80).unwrap_or_default(),
                        version: parts.get(5).filter(|v| !matches!(**v, "*" | "-" | "")).and_then(|v| clean::text(v, 60)),
                        from_including: opt("versionStartIncluding"),
                        from_excluding: opt("versionStartExcluding"),
                        to_including: opt("versionEndIncluding"),
                        to_excluding: opt("versionEndExcluding"),
                    };
                    if !affected.contains(&a) {
                        affected_total += 1;
                        if affected.len() < MAX_AFFECTED {
                            affected.push(a);
                        }
                    }
                }
            }
        }
    }
    let mut references: Vec<Reference> = Vec::new();
    let mut references_total = 0;
    let mut seen_keys: Vec<String> = Vec::new();
    for r in c.get("references").and_then(Value::as_array).into_iter().flatten() {
        let Some(url) = r.get("url").and_then(Value::as_str).and_then(clean::link) else { continue };
        // the same page listed as http:// and https:// (or with a trailing slash) is one reference; keep https
        let key = |u: &str| u.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_ascii_lowercase();
        if let Some(existing) = references.iter_mut().find(|x| key(&x.url) == key(&url)) {
            if url.starts_with("https://") && existing.url.starts_with("http://") {
                existing.url = url;
            }
            for t in clean::list(r.get("tags"), 8, 40) {
                if !existing.tags.contains(&t) && existing.tags.len() < 8 {
                    existing.tags.push(t);
                }
            }
            continue;
        }
        if seen_keys.contains(&key(&url)) {
            continue;
        }
        seen_keys.push(key(&url));
        references_total += 1;
        if references.len() < MAX_REFERENCES {
            references.push(Reference { url, tags: clean::list(r.get("tags"), 8, 40) });
        }
    }
    // advisories and patches first: they are what someone fixing this needs
    let rank = |r: &Reference| {
        let has = |t: &str| r.tags.iter().any(|x| x == t);
        if has("Vendor Advisory") {
            0
        } else if has("Patch") || has("Mitigation") {
            1
        } else if has("Exploit") {
            2
        } else {
            3
        }
    };
    references.sort_by_key(rank);
    let id = cve.to_ascii_uppercase();
    let status = c.get("vulnStatus").and_then(Value::as_str).and_then(|s| clean::text(s, 40));
    let published = c.get("published").and_then(Value::as_str).and_then(to_rfc3339);
    let last_modified = c.get("lastModified").and_then(Value::as_str).and_then(to_rfc3339);
    let details = NvdDetails {
        id: id.clone(),
        status: status.clone(),
        published: published.clone(),
        last_modified: last_modified.clone(),
        description: clean::text(&description, 4000).unwrap_or_default(),
        metrics,
        cwes: cwes.clone(),
        affected,
        affected_total,
        references,
        references_total,
        cisa_exploit_added: clean::field(c, "cisaExploitAdd", 10),
        cisa_required_action: clean::field(c, "cisaRequiredAction", 600),
        cisa_action_due: clean::field(c, "cisaActionDue", 10),
    };
    Ok(Some(NvdRecord { id, status, published, last_modified, description, cvss, cwes, products, details }))
}

impl NvdRecord {
    pub fn summary(&self) -> String {
        let mut p = vec![format!("NVD record for {}", self.id)];
        if let Some(s) = &self.status {
            p.push(format!("status {s}"));
        }
        if let Some((v, score, sev, vec)) = &self.cvss {
            p.push(format!("CVSS v{v} base score {score:.1} {sev}{}", if vec.is_empty() { String::new() } else { format!(" ({vec})") }));
        }
        if !self.cwes.is_empty() {
            p.push(self.cwes.join(", "));
        }
        p.push(format!("published {}, last modified {}", day(&self.published), day(&self.last_modified)));
        if !self.products.is_empty() {
            p.push(format!("affects {}", self.products.join(", ")));
        }
        if !self.description.is_empty() {
            let d: String = self.description.chars().take(320).collect();
            p.push(if self.description.chars().count() > 320 { format!("{d}…") } else { d });
        }
        p.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"resultsPerPage":1,"totalResults":1,"vulnerabilities":[{"cve":{"id":"CVE-2021-44228","vulnStatus":"Analyzed",
      "published":"2021-12-10T10:15:09.143","lastModified":"2026-08-11T19:33:44.513",
      "descriptions":[{"lang":"es","value":"Texto"},{"lang":"en","value":"Apache Log4j2   JNDI features\n do not protect against attacker controlled LDAP."}],
      "metrics":{"cvssMetricV2":[{"cvssData":{"version":"2.0","baseScore":9.3,"vectorString":"AV:N"},"baseSeverity":"HIGH"}],
                 "cvssMetricV31":[{"cvssData":{"version":"3.1","vectorString":"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:C/C:H/I:H/A:H","baseScore":10.0,"baseSeverity":"CRITICAL"}}]},
      "weaknesses":[{"description":[{"lang":"en","value":"CWE-917"},{"lang":"en","value":"NVD-CWE-Other"}]}],
      "configurations":[{"nodes":[{"cpeMatch":[{"vulnerable":true,"criteria":"cpe:2.3:a:apache:log4j:*:*:*:*:*:*:*:*","versionStartIncluding":"2.0.1","versionEndExcluding":"2.3.1"},{"vulnerable":false,"criteria":"cpe:2.3:o:x:y:*"}]}]}],
      "cisaExploitAdd":"2021-12-10","cisaActionDue":"2021-12-24","cisaRequiredAction":"For all affected software assets for which updates exist, apply updates.",
      "references":[{"url":"https://example.org/blog","tags":["Third Party Advisory"]},{"url":"javascript:alert(1)","tags":[]},
        {"url":"https://logging.apache.org/log4j/2.x/security.html","source":"x","tags":["Vendor Advisory","Mitigation"]},
        {"url":"https://example.org/blog"},{"url":"http://packetstormsecurity.com/files/165225","tags":["Exploit"]},
        {"url":"https://packetstormsecurity.com/files/165225/","tags":["Third Party Advisory"]}]}}]}"#;

    #[test]
    fn parses_a_realistic_record() {
        let r = parse(SAMPLE.as_bytes(), "cve-2021-44228").unwrap().unwrap();
        assert_eq!(r.id, "CVE-2021-44228");
        assert_eq!(r.cvss.as_ref().map(|c| (c.0.as_str(), c.1, c.2.as_str())), Some(("3.1", 10.0, "CRITICAL")), "prefers the newest CVSS version");
        assert_eq!(r.cwes, vec!["CWE-917"]);
        assert_eq!(r.products, vec!["apache log4j"], "non-vulnerable configuration entries are ignored");
        assert_eq!(r.published.as_deref(), Some("2021-12-10T10:15:09Z"));
        assert!(r.description.starts_with("Apache Log4j2 JNDI features do not"), "whitespace collapsed, English chosen");
        let s = r.summary();
        assert!(s.contains("CVSS v3.1 base score 10.0 CRITICAL") && s.contains("CWE-917") && s.contains("status Analyzed"));

        let d = &r.details;
        assert_eq!(
            d.metrics.iter().map(|m| (m.version.as_str(), m.score)).collect::<Vec<_>>(),
            vec![("3.1", 10.0), ("2.0", 9.3)],
            "every CVSS version is kept"
        );
        assert_eq!(d.affected.len(), 1);
        let a = &d.affected[0];
        assert_eq!((a.vendor.as_str(), a.product.as_str(), a.version.as_deref()), ("apache", "log4j", None));
        assert_eq!((a.from_including.as_deref(), a.to_excluding.as_deref()), (Some("2.0.1"), Some("2.3.1")));
        let urls: Vec<&str> = d.references.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(
            urls,
            vec!["https://logging.apache.org/log4j/2.x/security.html", "https://packetstormsecurity.com/files/165225/", "https://example.org/blog"],
            "vendor advisory first, exploit next; non-web links and duplicates (including http/https twins) dropped"
        );
        assert_eq!(d.references_total, 3);
        assert_eq!((d.cisa_exploit_added.as_deref(), d.cisa_action_due.as_deref()), (Some("2021-12-10"), Some("2021-12-24")));
    }

    #[test]
    fn empty_and_malformed_responses() {
        assert_eq!(parse(br#"{"totalResults":0,"vulnerabilities":[]}"#, "CVE-2000-0001").unwrap(), None);
        assert!(parse(b"<html>rate limited</html>", "CVE-2000-0001").is_err());
        assert!(parse(br#"{"foo":1}"#, "CVE-2000-0001").is_err());
        // A different CVE in the payload is not accepted as a match.
        assert_eq!(parse(SAMPLE.as_bytes(), "CVE-1999-0001").unwrap(), None);
    }
}
