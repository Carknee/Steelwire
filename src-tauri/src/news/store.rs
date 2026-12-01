//! Feed parsing, de-duplication, storage and article queries.

use super::categorize;
use crate::db::now;
use crate::error::{invalid, AppError, AppResult};
use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use rusqlite::{params, params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use url::Url;

pub const MAX_DESCRIPTION_CHARS: usize = 500;
pub const MAX_BODY_CHARS: usize = 6000;
const MAX_TITLE_CHARS: usize = 300;
const MAX_ENTRIES_PER_FEED: usize = 300;

#[derive(Debug, Clone, Default)]
pub struct ParsedEntry {
    pub guid: Option<String>,
    pub title: String,
    pub url: String,
    pub description: String,
    /// Fuller text from the feed itself when it supplies more than the short summary; empty otherwise.
    pub body: String,
    pub author: Option<String>,
    pub published: Option<DateTime<Utc>>,
    pub tags: Vec<String>,
}

static TAG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").expect("tag regex"));
static BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)</?(p|div|br|li|h[1-6]|tr|blockquote)\b[^>]*>").expect("block regex"));
static SCRIPT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<(script|style)\b.*?</(script|style)>").expect("script regex"));
static WS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("ws regex"));

/// Reduce feed HTML to plain text (the UI renders text only, never feed HTML) and cap its length.
pub fn clean_text(input: &str, max_chars: usize) -> String {
    let s = SCRIPT_RE.replace_all(input, " ");
    let s = BLOCK_RE.replace_all(&s, " ");
    let s = TAG_RE.replace_all(&s, "");
    let s = html_escape::decode_html_entities(&s);
    let s = WS_RE.replace_all(&s, " ");
    let s: String = s.trim().chars().filter(|c| !c.is_control() || *c == ' ').collect();
    if s.chars().count() > max_chars {
        let cut: String = s.chars().take(max_chars).collect();
        format!("{}…", cut.trim_end())
    } else {
        s
    }
}

const TRACKING_PARAMS: &[&str] =
    &["fbclid", "gclid", "mc_cid", "mc_eid", "ref", "ref_src", "cmpid", "cid", "feedType", "feedName", "_hsenc", "_hsmi", "igshid"];

/// Canonical form used for de-duplication: https, lowercase host, no fragment, no tracking params, no trailing slash.
pub fn canonical_url(raw: &str) -> Option<String> {
    let mut u = Url::parse(raw.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    u.host_str()?;
    let _ = u.set_scheme("https");
    let _ = u.set_username("");
    let _ = u.set_password(None);
    if u.port() == Some(80) || u.port() == Some(443) {
        let _ = u.set_port(None);
    }
    u.set_fragment(None);
    let kept: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| !k.to_ascii_lowercase().starts_with("utm_") && !TRACKING_PARAMS.iter().any(|t| t.eq_ignore_ascii_case(k)))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(kept);
    }
    let mut s = u.to_string();
    if s.ends_with('/') && u.path().len() > 1 {
        s.pop();
    }
    Some(s)
}

pub fn parse_feed(bytes: &[u8]) -> Result<Vec<ParsedEntry>, String> {
    let feed = feed_rs::parser::parse(bytes).map_err(|_| "the response is not a valid RSS/Atom feed".to_string())?;
    let mut out = Vec::new();
    for e in feed.entries.into_iter().take(MAX_ENTRIES_PER_FEED) {
        let title = e.title.as_ref().map(|t| clean_text(&t.content, MAX_TITLE_CHARS)).unwrap_or_default();
        let link =
            e.links.iter().find(|l| l.rel.as_deref().map(|r| r == "alternate").unwrap_or(true)).or_else(|| e.links.first()).map(|l| l.href.trim().to_string());
        let (Some(link), false) = (link, title.is_empty()) else { continue };
        if canonical_url(&link).is_none() {
            continue;
        }
        let raw_desc = e.summary.as_ref().map(|s| s.content.clone()).or_else(|| e.content.as_ref().and_then(|c| c.body.clone())).unwrap_or_default();
        let body_raw = e.content.as_ref().and_then(|c| c.body.clone()).unwrap_or_default();
        let body = clean_text(&body_raw, MAX_BODY_CHARS);
        let description_clean = clean_text(&raw_desc, MAX_DESCRIPTION_CHARS);
        let body = if body.chars().count() > description_clean.chars().count() + 80 { body } else { String::new() };
        let author = e.authors.first().and_then(|a| a.name.as_deref()).map(|n| clean_text(n, 100)).filter(|a| !a.is_empty());
        let tags: Vec<String> = e.categories.iter().map(|c| clean_text(c.label.as_deref().unwrap_or(&c.term), 40)).filter(|t| !t.is_empty()).take(8).collect();
        out.push(ParsedEntry {
            guid: Some(e.id).filter(|g| !g.is_empty()).map(|g| g.chars().take(500).collect()),
            title,
            url: link,
            description: description_clean,
            body,
            author,
            published: e.published.or(e.updated),
            tags,
        });
    }
    Ok(out)
}

/// The oldest publication time worth keeping for a retention of `days` (0 keeps everything).
pub fn retention_cutoff(days: i64, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    (days > 0).then(|| now - Duration::days(days))
}

/// Remove news older than the retention window. Saved (bookmarked) articles are always kept; their sources'
/// references, categories and any AI text about removed articles go with them. Returns how many were removed.
pub fn prune_old(conn: &Connection, days: i64, now: DateTime<Utc>) -> AppResult<usize> {
    let Some(cutoff) = retention_cutoff(days, now) else { return Ok(0) };
    let cutoff = cutoff.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    Ok(conn.execute("DELETE FROM news_articles WHERE is_bookmarked = 0 AND sort_at < ?1", [cutoff])?)
}

const STOP_WORDS: &[&str] = &[
    "a", "an", "the", "of", "to", "in", "on", "for", "and", "or", "with", "as", "at", "by", "from", "is", "are", "was", "were", "be", "its", "it", "this",
    "that", "after", "over", "into", "via", "says", "say", "new", "how", "why", "what",
];

/// Significant words of a headline, plus its numbers kept apart (so "3 zero-days" never matches "5 zero-days").
fn headline_words(title: &str) -> (std::collections::BTreeSet<String>, std::collections::BTreeSet<String>) {
    let lower = title.to_lowercase();
    let mut words = std::collections::BTreeSet::new();
    let mut numbers = std::collections::BTreeSet::new();
    for t in lower.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()) {
        if t.chars().any(|c| c.is_ascii_digit()) {
            numbers.insert(t.to_string());
        } else if !STOP_WORDS.contains(&t) {
            words.insert(t.to_string());
        }
    }
    (words, numbers)
}

/// Conservative "same story, different URL" check between two headlines from different feeds. Both need at least five
/// significant words, the same numbers (CVE ids, versions, counts) and at least 80% of their words in common. Sharing a
/// CVE or a topic is never enough on its own.
pub fn same_headline(a: &str, b: &str) -> bool {
    let (wa, na) = headline_words(a);
    let (wb, nb) = headline_words(b);
    if wa.len() < 5 || wb.len() < 5 || na != nb {
        return false;
    }
    let common = wa.intersection(&wb).count() as f64;
    let union = wa.union(&wb).count() as f64;
    common / union >= 0.8
}

/// An existing article from another feed, published within 48 hours, with the same headline by `same_headline`, that
/// this feed has not already referenced (a feed's own two stories are never merged).
fn near_duplicate(tx: &Connection, source_id: &str, title: &str, at: DateTime<Utc>) -> AppResult<Option<i64>> {
    let fmt = |d: DateTime<Utc>| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut stmt = tx.prepare_cached(
        "SELECT a.id, a.title FROM news_articles a
         WHERE a.source_id != ?1 AND a.sort_at BETWEEN ?2 AND ?3
           AND NOT EXISTS (SELECT 1 FROM news_article_refs r WHERE r.article_id = a.id AND r.source_id = ?1)
         ORDER BY a.sort_at DESC LIMIT 400",
    )?;
    let rows = stmt
        .query_map(params![source_id, fmt(at - Duration::hours(48)), fmt(at + Duration::hours(48))], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (id, other) = row?;
        if same_headline(title, &other) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Store entries for one source. Returns the number of NEW articles.
/// A story already known (same canonical URL, same source GUID, or the same headline from another feed within 48
/// hours) only gains a source reference. (Tests; the refresh uses `ingest_since` with the retention window.)
#[cfg(test)]
pub fn ingest(conn: &Connection, source_id: &str, source_kind: &str, entries: &[ParsedEntry]) -> AppResult<usize> {
    ingest_since(conn, source_id, source_kind, entries, None)
}

/// Like `ingest`, but entries published before `oldest` (the retention window) are skipped, so stories that were
/// pruned do not come back from a feed that still lists them.
pub fn ingest_since(conn: &Connection, source_id: &str, source_kind: &str, entries: &[ParsedEntry], oldest: Option<DateTime<Utc>>) -> AppResult<usize> {
    let tx = conn.unchecked_transaction()?;
    let retrieved = Utc::now();
    let retrieved_s = retrieved.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut new_count = 0;
    for e in entries {
        let Some(canon) = canonical_url(&e.url) else { continue };

        let by_guid: Option<i64> = match &e.guid {
            Some(g) => tx.query_row("SELECT article_id FROM news_article_refs WHERE source_id = ?1 AND guid = ?2", params![source_id, g], |r| r.get(0)).ok(),
            None => None,
        };
        let mut existing: Option<i64> = by_guid.or_else(|| tx.query_row("SELECT id FROM news_articles WHERE canonical_url = ?1", [&canon], |r| r.get(0)).ok());
        // Never trust future-dated items for ordering.
        let published = e.published.filter(|p| *p <= retrieved + Duration::hours(1));
        if existing.is_none() {
            if let (Some(p), Some(o)) = (published, oldest) {
                if p < o {
                    continue; // older than the retention window
                }
            }
            existing = near_duplicate(&tx, source_id, &e.title, published.unwrap_or(retrieved))?;
        }

        let article_id = match existing {
            Some(id) => id,
            None => {
                let published_s = published.map(|p| p.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
                let sort_at = published_s.clone().unwrap_or_else(|| retrieved_s.clone());
                let class = categorize::classify(&e.title, &e.description, source_kind);
                tx.execute(
                    "INSERT INTO news_articles (source_id, title, url, canonical_url, description, author, published_at, retrieved_at,
                        sort_at, feed_tags, highlight, cves, body)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        source_id,
                        e.title,
                        e.url,
                        canon,
                        e.description,
                        e.author,
                        published_s,
                        retrieved_s,
                        sort_at,
                        serde_json::to_string(&e.tags)?,
                        class.highlight,
                        serde_json::to_string(&class.cves)?,
                        Some(e.body.as_str()).filter(|b| !b.is_empty())
                    ],
                )?;
                let id = tx.last_insert_rowid();
                for c in class.categories {
                    tx.execute("INSERT OR IGNORE INTO news_article_categories (article_id, category) VALUES (?1, ?2)", params![id, c])?;
                }
                new_count += 1;
                id
            }
        };
        if !e.body.is_empty() {
            // an article first seen without full text gains it when a later fetch (or another feed) has it
            tx.execute("UPDATE news_articles SET body = ?1 WHERE id = ?2 AND (body IS NULL OR body = '')", params![e.body, article_id])?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO news_article_refs (article_id, source_id, url, guid, seen_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![article_id, source_id, e.url, e.guid, retrieved_s],
        )?;
    }
    tx.commit()?;
    Ok(new_count)
}

/// The best text we have for an article: the feed's full text if it supplied any, else its short summary.
pub fn article_text(conn: &Connection, id: i64) -> crate::error::AppResult<(String, String, bool)> {
    let (title, desc, body): (String, String, Option<String>) = conn
        .query_row("SELECT title, description, body FROM news_articles WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| crate::error::AppError::NotFound("article".into()))?;
    match body.filter(|b| !b.is_empty()) {
        Some(b) => Ok((title, b, true)),
        None => Ok((title, desc, false)),
    }
}

// ---------- queries ----------

#[derive(Debug, Clone, Serialize)]
pub struct Article {
    pub id: i64,
    pub source_id: String,
    pub source_name: String,
    pub source_official: bool,
    pub title: String,
    pub url: String,
    pub description: String,
    pub author: Option<String>,
    pub published_at: Option<String>,
    pub retrieved_at: String,
    pub categories: Vec<String>,
    pub feed_tags: Vec<String>,
    pub highlight: Option<String>,
    pub cves: Vec<String>,
    /// The article's CVEs that are in the local copy of CISA's known-exploited list: evidence, not a keyword guess.
    pub kev_cves: Vec<String>,
    pub is_read: bool,
    pub is_bookmarked: bool,
    pub also_reported_by: Vec<String>,
    /// The Relevant to Me item this article affects, when it matched one (see `ai.rs`).
    pub relevant_to: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ArticleFilter {
    pub source_id: Option<String>,
    pub category: Option<String>,
    #[serde(default)]
    pub unread_only: bool,
    #[serde(default)]
    pub bookmarked_only: bool,
    #[serde(default)]
    pub highlighted_only: bool,
    /// Only articles that matched the Relevant to Me list.
    #[serde(default)]
    pub relevant_only: bool,
    pub query: Option<String>,
    /// Only articles whose text mentions this CVE id.
    pub cve: Option<String>,
    /// newest (default) | oldest | source | unread
    pub sort: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct ArticlePage {
    pub articles: Vec<Article>,
    pub total: i64,
    pub unread_total: i64,
}

fn where_clause(f: &ArticleFilter) -> (String, Vec<Value>) {
    let mut clauses: Vec<String> = vec!["s.enabled = 1".into()];
    let mut args: Vec<Value> = vec![];
    if let Some(s) = f.source_id.as_deref().filter(|s| !s.is_empty()) {
        clauses.push("a.source_id = ?".into());
        args.push(Value::Text(s.to_string()));
    }
    if let Some(c) = f.category.as_deref().filter(|s| !s.is_empty()) {
        clauses.push("EXISTS (SELECT 1 FROM news_article_categories c WHERE c.article_id = a.id AND c.category = ?)".into());
        args.push(Value::Text(c.to_string()));
    }
    if f.unread_only {
        clauses.push("a.is_read = 0".into());
    }
    if f.bookmarked_only {
        clauses.push("a.is_bookmarked = 1".into());
    }
    if f.highlighted_only {
        clauses.push("a.highlight IS NOT NULL".into());
    }
    if f.relevant_only {
        clauses.push("EXISTS (SELECT 1 FROM article_relevance r WHERE r.article_id = a.id AND r.matched IS NOT NULL)".into());
    }
    if let Some(cve) = f.cve.as_deref().and_then(crate::indicators::normalize_cve) {
        clauses.push("a.cves LIKE ?".into());
        args.push(Value::Text(format!("%\"{cve}\"%")));
    }
    if let Some(q) = f.query.as_deref() {
        if let Some(fts) = crate::search::fts_query(q) {
            clauses.push("a.id IN (SELECT rowid FROM news_fts WHERE news_fts MATCH ?)".into());
            args.push(Value::Text(fts));
        } else if !q.trim().is_empty() {
            clauses.push("0".into());
        }
    }
    (clauses.join(" AND "), args)
}

/// Whitelisted ORDER BY fragments (never built from user text).
fn order_clause(sort: Option<&str>) -> &'static str {
    match sort {
        Some("oldest") => "a.sort_at ASC, a.id ASC",
        Some("source") => "s.name COLLATE NOCASE ASC, a.sort_at DESC, a.id DESC",
        Some("unread") => "a.is_read ASC, a.sort_at DESC, a.id DESC",
        _ => "a.sort_at DESC, a.id DESC",
    }
}

pub fn list_articles(conn: &Connection, f: &ArticleFilter) -> AppResult<ArticlePage> {
    let (wc, mut args) = where_clause(f);
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM news_articles a JOIN news_sources s ON s.id = a.source_id WHERE {wc}"),
        params_from_iter(args.iter()),
        |r| r.get(0),
    )?;
    let unread_total: i64 =
        conn.query_row("SELECT COUNT(*) FROM news_articles a JOIN news_sources s ON s.id = a.source_id WHERE s.enabled = 1 AND a.is_read = 0", [], |r| {
            r.get(0)
        })?;
    args.push(Value::Integer(f.limit.unwrap_or(100).clamp(1, 500)));
    args.push(Value::Integer(f.offset.unwrap_or(0).max(0)));
    let order = order_clause(f.sort.as_deref());
    let sql = format!(
        "SELECT a.id, a.source_id, s.name, s.official, a.title, a.url, a.description, a.author, a.published_at, a.retrieved_at,
                a.feed_tags, a.highlight, a.cves, a.is_read, a.is_bookmarked,
                (SELECT r.matched FROM article_relevance r WHERE r.article_id = a.id)
         FROM news_articles a JOIN news_sources s ON s.id = a.source_id
         WHERE {wc} ORDER BY {order} LIMIT ? OFFSET ?"
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut articles = stmt
        .query_map(params_from_iter(args.iter()), |r| {
            let tags: String = r.get(10)?;
            let cves: String = r.get(12)?;
            Ok(Article {
                id: r.get(0)?,
                source_id: r.get(1)?,
                source_name: r.get(2)?,
                source_official: r.get::<_, i64>(3)? != 0,
                title: r.get(4)?,
                url: r.get(5)?,
                description: r.get(6)?,
                author: r.get(7)?,
                published_at: r.get(8)?,
                retrieved_at: r.get(9)?,
                categories: vec![],
                feed_tags: serde_json::from_str(&tags).unwrap_or_default(),
                highlight: r.get(11)?,
                cves: serde_json::from_str(&cves).unwrap_or_default(),
                kev_cves: vec![],
                is_read: r.get::<_, i64>(13)? != 0,
                is_bookmarked: r.get::<_, i64>(14)? != 0,
                also_reported_by: vec![],
                relevant_to: r.get(15)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for a in &mut articles {
        let mut cs = conn.prepare_cached("SELECT category FROM news_article_categories WHERE article_id = ?1")?;
        a.categories = cs.query_map([a.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        a.categories.sort_by_key(|c| crate::news::categorize::ALL.iter().position(|x| x == c).unwrap_or(usize::MAX));
        let mut ks = conn.prepare_cached("SELECT EXISTS(SELECT 1 FROM kev_entries WHERE cve_id = ?1)")?;
        for c in &a.cves {
            if ks.query_row([c], |r| r.get::<_, bool>(0))? {
                a.kev_cves.push(c.clone());
            }
        }
        let mut rs = conn.prepare_cached(
            "SELECT s.name FROM news_article_refs r JOIN news_sources s ON s.id = r.source_id
             WHERE r.article_id = ?1 AND r.source_id != ?2 ORDER BY s.name",
        )?;
        a.also_reported_by = rs.query_map(params![a.id, a.source_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    }
    Ok(ArticlePage { articles, total, unread_total })
}

pub fn set_read(conn: &Connection, ids: &[i64], read: bool) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    for id in ids.iter().take(1000) {
        tx.execute("UPDATE news_articles SET is_read = ?1 WHERE id = ?2", params![read as i64, id])?;
    }
    tx.commit()?;
    Ok(())
}

/// Mark everything matching the filter as read (ignores paging).
pub fn mark_all_read(conn: &Connection, f: &ArticleFilter) -> AppResult<usize> {
    let (wc, args) = where_clause(f);
    let n = conn.execute(
        &format!("UPDATE news_articles SET is_read = 1 WHERE id IN (SELECT a.id FROM news_articles a JOIN news_sources s ON s.id = a.source_id WHERE {wc})"),
        params_from_iter(args.iter()),
    )?;
    Ok(n)
}

pub fn set_bookmark(conn: &Connection, id: i64, bookmarked: bool) -> AppResult<()> {
    let n = conn.execute(
        "UPDATE news_articles SET is_bookmarked = ?1, bookmarked_at = ?2 WHERE id = ?3",
        params![bookmarked as i64, if bookmarked { Some(now()) } else { None }, id],
    )?;
    if n == 0 {
        return Err(AppError::NotFound(format!("Article {id} not found")));
    }
    Ok(())
}

pub fn require_http_url(url: &str) -> AppResult<Url> {
    match Url::parse(url) {
        Ok(u) if matches!(u.scheme(), "http" | "https") && u.host_str().is_some() => Ok(u),
        _ => invalid("Only http(s) links can be opened"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::news::sources;

    const RSS: &str = r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel><title>T</title>
<item><title>Zero-day in Acme VPN &amp; more</title><link>https://example.com/a?utm_source=x&amp;id=7#top</link>
 <guid>g-1</guid><pubDate>Tue, 21 Oct 2025 10:00:00 GMT</pubDate><dc:creator>Jane</dc:creator>
 <description>&lt;p&gt;Attackers are &lt;b&gt;actively exploited&lt;/b&gt; CVE-2025-9999.&lt;script&gt;alert(1)&lt;/script&gt;&lt;/p&gt;</description>
 <category>vpn</category></item>
<item><title>Second</title><link>javascript:alert(1)</link></item>
<item><title></title><link>https://example.com/empty</link></item>
<item><title>No date</title><link>http://Example.com/b/</link><guid>g-2</guid></item>
</channel></rss>"#;

    const ATOM: &str = r#"<?xml version="1.0"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>A</title><id>urn:a</id><updated>2025-10-21T12:00:00Z</updated>
<entry><title>Same story, other feed</title><id>atom-1</id><updated>2025-10-21T12:00:00Z</updated>
 <link rel="alternate" href="https://example.com/a?id=7"/><summary>Short</summary></entry>
</feed>"#;

    #[test]
    fn keeps_the_feeds_own_full_text_only_when_it_adds_something() {
        let rss = r#"<?xml version="1.0"?><rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel><title>T</title>
<item><title>Rich</title><link>https://example.com/rich</link><description>Short summary.</description>
 <content:encoded><![CDATA[<p>Short summary.</p><p>The full story continues with plenty of extra detail about who is affected and which versions need the patch. <script>x()</script></p>]]></content:encoded></item>
<item><title>Plain</title><link>https://example.com/plain</link><description>Only a summary here.</description></item>
</channel></rss>"#;
        let e = parse_feed(rss.as_bytes()).unwrap();
        assert!(e[0].body.contains("who is affected") && !e[0].body.contains("x()"), "body is cleaned text: {:?}", e[0].body);
        assert!(e[1].body.is_empty(), "no extra text means no body");

        // stored, then readable; a later fetch that finally has a body fills it in
        let c = crate::db::open_memory();
        crate::news::sources::seed(&c).unwrap();
        ingest(&c, "krebs", "publication", &[ParsedEntry { body: String::new(), ..e[0].clone() }]).unwrap();
        let id = list_articles(&c, &Default::default()).unwrap().articles[0].id;
        assert!(!article_text(&c, id).unwrap().2);
        ingest(&c, "krebs", "publication", &[e[0].clone()]).unwrap();
        let (_, text, full) = article_text(&c, id).unwrap();
        assert!(full && text.contains("which versions need the patch"));
    }

    #[test]
    fn cleans_html_to_text() {
        assert_eq!(clean_text("<p>Hello &amp; <b>world</b></p><script>x()</script>", 100), "Hello & world");
        assert_eq!(clean_text("a\n\n   b", 100), "a b");
        assert_eq!(clean_text(&"x".repeat(1000), 10), format!("{}…", "x".repeat(10)));
    }

    #[test]
    fn canonicalizes_urls() {
        assert_eq!(canonical_url("http://Example.com/a/?utm_source=x&utm_medium=y#f").unwrap(), "https://example.com/a");
        assert_eq!(canonical_url("https://example.com/a?id=7&fbclid=zz").unwrap(), "https://example.com/a?id=7");
        assert_eq!(canonical_url("https://example.com/").unwrap(), "https://example.com/");
        assert!(canonical_url("javascript:alert(1)").is_none());
        assert!(canonical_url("ftp://example.com/x").is_none());
    }

    #[test]
    fn parses_rss_dropping_unsafe_and_empty_entries() {
        let e = parse_feed(RSS.as_bytes()).unwrap();
        assert_eq!(e.len(), 2, "javascript: link and empty title must be dropped");
        assert_eq!(e[0].title, "Zero-day in Acme VPN & more");
        assert!(!e[0].description.contains('<') && !e[0].description.contains("alert"));
        assert_eq!(e[0].author.as_deref(), Some("Jane"));
        assert_eq!(e[0].tags, vec!["vpn"]);
        assert!(e[0].published.is_some() && e[1].published.is_none());
        assert!(parse_feed(b"<html><body>not a feed</body></html>").is_err());
    }

    #[test]
    fn ingest_dedupes_and_keeps_multiple_source_refs() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        let n = ingest(&c, "krebs", "publication", &parse_feed(RSS.as_bytes()).unwrap()).unwrap();
        assert_eq!(n, 2);
        // Re-ingesting the same feed adds nothing.
        assert_eq!(ingest(&c, "krebs", "publication", &parse_feed(RSS.as_bytes()).unwrap()).unwrap(), 0);
        // Another source reporting the same canonical URL adds only a reference.
        assert_eq!(ingest(&c, "schneier", "research", &parse_feed(ATOM.as_bytes()).unwrap()).unwrap(), 0);

        let page = list_articles(&c, &ArticleFilter::default()).unwrap();
        assert_eq!(page.total, 2);
        let a = page.articles.iter().find(|a| a.title.starts_with("Zero-day")).unwrap();
        assert_eq!(a.source_name, "Krebs on Security");
        assert_eq!(a.also_reported_by, vec!["Schneier on Security"]);
        assert_eq!(a.highlight.as_deref(), Some("exploitation"));
        assert_eq!(a.cves, vec!["CVE-2025-9999"]);
        assert!(a.categories.contains(&"Vulnerabilities".to_string()));
        assert_eq!(a.url, "https://example.com/a?utm_source=x&id=7#top", "original publisher URL is preserved");
        // Undated item gets the retrieval time for ordering but no fabricated publication date.
        let undated = page.articles.iter().find(|a| a.title == "No date").unwrap();
        assert!(undated.published_at.is_none());
    }

    #[test]
    fn future_dates_are_not_trusted() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        let future = Utc::now() + Duration::days(30);
        let e = ParsedEntry {
            guid: None,
            title: "Future".into(),
            url: "https://example.com/f".into(),
            description: String::new(),
            author: None,
            published: Some(future),
            tags: vec![],
            ..Default::default()
        };
        ingest(&c, "krebs", "publication", &[e]).unwrap();
        let a = &list_articles(&c, &ArticleFilter::default()).unwrap().articles[0];
        assert!(a.published_at.is_none());
    }

    #[test]
    fn filters_read_bookmark_search_and_source() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        ingest(&c, "krebs", "publication", &parse_feed(RSS.as_bytes()).unwrap()).unwrap();
        let all = list_articles(&c, &ArticleFilter::default()).unwrap();
        assert_eq!(all.unread_total, 2);
        let id = all.articles[0].id;
        set_read(&c, &[id], true).unwrap();
        set_bookmark(&c, id, true).unwrap();
        assert_eq!(list_articles(&c, &ArticleFilter { unread_only: true, ..Default::default() }).unwrap().total, 1);
        assert_eq!(list_articles(&c, &ArticleFilter { bookmarked_only: true, ..Default::default() }).unwrap().total, 1);
        assert_eq!(list_articles(&c, &ArticleFilter { query: Some("acme vpn".into()), ..Default::default() }).unwrap().total, 1);
        assert_eq!(list_articles(&c, &ArticleFilter { query: Some("nonexistentterm".into()), ..Default::default() }).unwrap().total, 0);
        assert_eq!(list_articles(&c, &ArticleFilter { source_id: Some("schneier".into()), ..Default::default() }).unwrap().total, 0);
        assert_eq!(list_articles(&c, &ArticleFilter { category: Some("Vulnerabilities".into()), ..Default::default() }).unwrap().total, 1);
        assert_eq!(list_articles(&c, &ArticleFilter { cve: Some("cve-2025-9999".into()), ..Default::default() }).unwrap().total, 1);
        assert_eq!(list_articles(&c, &ArticleFilter { cve: Some("CVE-2025-1111".into()), ..Default::default() }).unwrap().total, 0);
        // the KEV flag is set only from the local known-exploited list, never from keywords
        let flagged =
            |c: &Connection| list_articles(c, &ArticleFilter { cve: Some("CVE-2025-9999".into()), ..Default::default() }).unwrap().articles[0].kev_cves.clone();
        assert!(flagged(&c).is_empty());
        c.execute("INSERT INTO kev_entries (cve_id, raw, fetched_at) VALUES ('CVE-2025-9999', '{}', 't')", []).unwrap();
        assert_eq!(flagged(&c), vec!["CVE-2025-9999"]);
        assert_eq!(mark_all_read(&c, &ArticleFilter::default()).unwrap(), 2);
        assert_eq!(list_articles(&c, &ArticleFilter::default()).unwrap().unread_total, 0);
        assert!(set_bookmark(&c, 9999, true).is_err());
    }

    fn entry(title: &str, url: &str, published: Option<DateTime<Utc>>) -> ParsedEntry {
        ParsedEntry { title: title.into(), url: url.into(), published, ..Default::default() }
    }

    #[test]
    fn same_headline_is_conservative() {
        let a = "Critical Fortinet FortiOS flaw exploited to breach government networks";
        assert!(same_headline(a, "Critical Fortinet FortiOS flaw exploited to breach government networks"));
        assert!(same_headline(a, "Critical Fortinet FortiOS flaw exploited to breach government networks!"), "punctuation does not matter");
        // same event, different headline: kept separate
        assert!(!same_headline(a, "Government agencies hit as hackers abuse FortiOS bug"));
        // same CVE, different story: kept separate
        assert!(!same_headline("Microsoft patches CVE-2025-1234 in Exchange Server today", "Ransomware gangs abuse CVE-2025-1234 against hospitals worldwide"));
        // numbers must match exactly
        assert!(!same_headline(
            "Microsoft patches 3 actively exploited zero-day vulnerabilities in Windows",
            "Microsoft patches 5 actively exploited zero-day vulnerabilities in Windows"
        ));
        assert!(!same_headline("Apple fixes WebKit zero-day CVE-2025-1111 used in attacks", "Apple fixes WebKit zero-day CVE-2025-2222 used in attacks"));
        // too short to judge
        assert!(!same_headline("Patch now", "Patch now"));
    }

    #[test]
    fn the_same_headline_from_another_feed_within_48_hours_becomes_one_story() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        let t = Utc::now() - Duration::days(5);
        let title = "Critical Fortinet FortiOS flaw exploited to breach government networks";
        assert_eq!(ingest(&c, "krebs", "publication", &[entry(title, "https://a.example/story", Some(t))]).unwrap(), 1);
        assert_eq!(ingest(&c, "schneier", "publication", &[entry(title, "https://b.example/other-url", Some(t + Duration::hours(5)))]).unwrap(), 0, "merged");
        let all = list_articles(&c, &ArticleFilter::default()).unwrap();
        assert_eq!(all.total, 1);
        assert_eq!(all.articles[0].also_reported_by, vec!["Schneier on Security"]);
        // three days later the same words are a different story
        assert_eq!(ingest(&c, "bleepingcomputer", "publication", &[entry(title, "https://c.example/x", Some(t + Duration::days(3)))]).unwrap(), 1);
        // and a feed never merges two of its own articles
        assert_eq!(ingest(&c, "krebs", "publication", &[entry(title, "https://a.example/follow-up", Some(t + Duration::hours(1)))]).unwrap(), 1);
        assert_eq!(list_articles(&c, &ArticleFilter::default()).unwrap().total, 3);
    }

    #[test]
    fn retention_removes_old_unsaved_news_only_and_old_items_do_not_come_back() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        let now = Utc::now();
        let old = now - Duration::days(120);
        ingest(
            &c,
            "krebs",
            "publication",
            &[
                entry("Old story about a breach at a company", "https://e.com/old", Some(old)),
                entry("Old story that someone saved for later", "https://e.com/saved", Some(old)),
                entry("Fresh story from this week", "https://e.com/new", Some(now - Duration::days(1))),
            ],
        )
        .unwrap();
        let saved = list_articles(&c, &ArticleFilter::default()).unwrap().articles.into_iter().find(|a| a.url.ends_with("/saved")).unwrap().id;
        set_bookmark(&c, saved, true).unwrap();
        assert_eq!(prune_old(&c, 0, now).unwrap(), 0, "0 keeps everything");
        assert_eq!(prune_old(&c, 90, now).unwrap(), 1);
        let left: Vec<String> = list_articles(&c, &ArticleFilter::default()).unwrap().articles.into_iter().map(|a| a.url).collect();
        assert!(left.iter().any(|u| u.ends_with("/saved")), "saved articles are never removed");
        assert!(left.iter().any(|u| u.ends_with("/new")));
        assert!(!left.iter().any(|u| u.ends_with("/old")));
        // the feed still lists the old story: it is not re-imported as new
        let cutoff = retention_cutoff(90, now);
        assert_eq!(
            ingest_since(&c, "krebs", "publication", &[entry("Old story about a breach at a company", "https://e.com/old", Some(old))], cutoff).unwrap(),
            0
        );
        // undated items use the time they were fetched, so they are kept
        assert_eq!(ingest_since(&c, "krebs", "publication", &[entry("Undated item from a feed", "https://e.com/undated", None)], cutoff).unwrap(), 1);
        // search index stays consistent after deletes
        assert_eq!(list_articles(&c, &ArticleFilter { query: Some("breach".into()), ..Default::default() }).unwrap().total, 0);
    }

    #[test]
    fn sorting_is_whitelisted_and_works() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        let mk = |t: &str, u: &str, d: Option<i64>| ParsedEntry {
            guid: None,
            title: t.into(),
            url: u.into(),
            description: String::new(),
            author: None,
            published: d.map(|h| Utc::now() - Duration::hours(h)),
            tags: vec![],
            ..Default::default()
        };
        ingest(&c, "schneier", "research", &[mk("Old schneier", "https://e.com/1", Some(48)), mk("New schneier", "https://e.com/2", Some(1))]).unwrap();
        ingest(&c, "bleepingcomputer", "publication", &[mk("Mid ransomware", "https://e.com/3", Some(24))]).unwrap();
        let titles = |sort: &str| {
            list_articles(&c, &ArticleFilter { sort: Some(sort.into()), ..Default::default() })
                .unwrap()
                .articles
                .into_iter()
                .map(|a| a.title)
                .collect::<Vec<_>>()
        };
        assert_eq!(titles("newest"), vec!["New schneier", "Mid ransomware", "Old schneier"]);
        assert_eq!(titles("oldest"), vec!["Old schneier", "Mid ransomware", "New schneier"]);
        assert_eq!(titles("source")[0], "Mid ransomware", "BleepingComputer sorts before Schneier");
        let id = list_articles(&c, &ArticleFilter::default()).unwrap().articles[0].id;
        set_read(&c, &[id], true).unwrap();
        assert_eq!(titles("unread").last().unwrap(), "New schneier", "read items sort last");
        assert_eq!(titles("category").len(), 3);
        assert_eq!(titles("DROP TABLE news_articles; --"), titles("newest"), "unknown sort values fall back to the default");
    }

    #[test]
    fn disabled_sources_are_hidden_but_cached() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        ingest(&c, "krebs", "publication", &parse_feed(RSS.as_bytes()).unwrap()).unwrap();
        sources::set_enabled(&c, "krebs", false).unwrap();
        assert_eq!(list_articles(&c, &ArticleFilter::default()).unwrap().total, 0);
        sources::set_enabled(&c, "krebs", true).unwrap();
        assert_eq!(list_articles(&c, &ArticleFilter::default()).unwrap().total, 2);
    }

    #[test]
    fn only_http_links_open() {
        assert!(require_http_url("https://example.com").is_ok());
        assert!(require_http_url("file:///c:/windows/system32/calc.exe").is_err());
        assert!(require_http_url("javascript:alert(1)").is_err());
        assert!(require_http_url("ms-msdt:/id").is_err());
    }
}
