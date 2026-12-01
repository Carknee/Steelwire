//! Everything an external service returns is untrusted. These helpers turn it into plain, bounded values before it
//! is stored or shown: control characters removed, whitespace collapsed, length and list sizes capped.

use serde_json::Value;

/// Plain text, at most `max` characters (an ellipsis marks a cut). Empty results become None.
pub fn text(s: &str, max: usize) -> Option<String> {
    let one: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if one.is_empty() {
        return None;
    }
    if one.chars().count() > max {
        Some(format!("{}…", one.chars().take(max).collect::<String>()))
    } else {
        Some(one)
    }
}

/// A string field of a JSON object, cleaned.
pub fn field(v: &Value, key: &str, max: usize) -> Option<String> {
    v.get(key).and_then(Value::as_str).and_then(|s| text(s, max))
}

/// A list of strings from a JSON array, cleaned, de-duplicated (keeping order) and capped.
pub fn list(v: Option<&Value>, max_items: usize, max_len: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if let Some(t) = text(s, max_len) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
        if out.len() >= max_items {
            break;
        }
    }
    out
}

/// An http(s) link from an external answer, or None. Anything else (javascript:, data:, relative paths) is dropped.
pub fn link(s: &str) -> Option<String> {
    let u = url::Url::parse(s.trim()).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string()).filter(|s| s.len() <= 2048)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hostile_strings_are_neutralised() {
        assert_eq!(text("  a\u{0}b\n\tc  ", 10).as_deref(), Some("a b c"));
        assert_eq!(text(&"x".repeat(50), 5).as_deref(), Some("xxxxx…"));
        assert_eq!(text("   ", 5), None);
        assert_eq!(list(Some(&json!(["a", "a", 3, "b", "c"])), 2, 10), vec!["a", "b"]);
        assert_eq!(list(Some(&json!("not a list")), 5, 10), Vec::<String>::new());
        assert_eq!(link("javascript:alert(1)"), None);
        assert_eq!(link("https://example.com/a").as_deref(), Some("https://example.com/a"));
        assert_eq!(link("/relative"), None);
    }
}
