//! CVE id validation and normalization. The normalized form (upper case) is used for identity; what was typed is kept
//! alongside it.

use crate::error::{invalid, AppResult};

/// "cve-2024-3094" → "CVE-2024-3094"; None when it isn't a CVE id.
pub fn normalize_cve(s: &str) -> Option<String> {
    let up = s.trim().to_ascii_uppercase();
    let rest = up.strip_prefix("CVE-")?;
    let (year, seq) = rest.split_once('-')?;
    if year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()) && seq.len() >= 4 && seq.len() <= 12 && seq.chars().all(|c| c.is_ascii_digit()) {
        Some(up)
    } else {
        None
    }
}

/// A CVE id from what was typed, or a message saying what a CVE id looks like.
pub fn parse_cve(raw: &str) -> AppResult<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return invalid("Type a CVE id, for example CVE-2024-3094");
    }
    if raw.len() > 64 {
        return invalid("That is too long to be a CVE id");
    }
    match normalize_cve(raw) {
        Some(c) => Ok(c),
        None => invalid("Not a CVE id. A CVE id looks like CVE-2024-3094: CVE, the year, then a number of 4 or more digits."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cve_ids_are_validated_and_normalized() {
        assert_eq!(parse_cve(" cve-2024-3094 ").unwrap(), "CVE-2024-3094");
        assert_eq!(parse_cve("CVE-2021-1234567").unwrap(), "CVE-2021-1234567");
        for bad in ["", "   ", "CVE-24-1", "CVE-2024-123", "CVE-2024", "example.com", "8.8.8.8", "CVE-2024-12a4", &"9".repeat(80)] {
            assert!(parse_cve(bad).is_err(), "should reject {bad:?}");
        }
    }
}
