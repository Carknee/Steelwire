//! Local search: looked-up CVEs (substring) and cached news (SQLite FTS5).

use crate::entities::Entity;
use crate::error::AppResult;
use rusqlite::Connection;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct NewsHit {
    pub article_id: i64,
    pub title: String,
    pub source_name: String,
    pub url: String,
    pub published_at: Option<String>,
    pub snippet: String,
}

#[derive(Debug, Serialize)]
pub struct SearchResults {
    pub query: String,
    pub entities: Vec<Entity>,
    pub articles: Vec<NewsHit>,
}

/// Turn free text into a safe FTS5 query: alphanumeric tokens, quoted, last one as a prefix.
pub fn fts_query(q: &str) -> Option<String> {
    let terms: Vec<&str> = q.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).take(12).collect();
    if terms.is_empty() {
        return None;
    }
    let n = terms.len();
    Some(terms.iter().enumerate().map(|(i, t)| if i + 1 == n { format!("\"{t}\"*") } else { format!("\"{t}\"") }).collect::<Vec<_>>().join(" "))
}

pub fn search(conn: &Connection, query: &str) -> AppResult<SearchResults> {
    let q = query.trim();
    let mut res = SearchResults { query: q.to_string(), entities: vec![], articles: vec![] };
    if q.is_empty() {
        return Ok(res);
    }
    let q: String = q.chars().take(200).collect();

    let mut stmt = conn.prepare(
        "SELECT id FROM entities WHERE type = 'cve' AND (instr(lower(value), lower(?1)) > 0 OR instr(lower(original), lower(?1)) > 0)
         ORDER BY created_at DESC LIMIT 50",
    )?;
    let ids: Vec<i64> = stmt.query_map([&q], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for id in ids {
        res.entities.push(crate::entities::get_entity_row(conn, id)?);
    }

    if let Some(fts) = fts_query(&q) {
        let mut stmt = conn.prepare(
            "SELECT a.id, a.title, s.name, a.url, a.published_at, snippet(news_fts, 1, '', '', '…', 16)
             FROM news_fts JOIN news_articles a ON a.id = news_fts.rowid
             JOIN news_sources s ON s.id = a.source_id
             WHERE news_fts MATCH ?1 ORDER BY rank LIMIT 50",
        )?;
        res.articles = stmt
            .query_map([&fts], |r| {
                Ok(NewsHit { article_id: r.get(0)?, title: r.get(1)?, source_name: r.get(2)?, url: r.get(3)?, published_at: r.get(4)?, snippet: r.get(5)? })
            })?
            .collect::<Result<_, _>>()?;
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;
    use crate::entities::{add_cve, upsert_entity};
    use crate::news::{sources, store as news};

    #[test]
    fn fts_query_is_sanitized() {
        assert_eq!(fts_query("ransom ware").unwrap(), "\"ransom\" \"ware\"*");
        assert_eq!(fts_query("\"; DROP TABLE x; --").unwrap(), "\"DROP\" \"TABLE\" \"x\"*");
        assert!(fts_query("***").is_none());
    }

    #[test]
    fn searches_looked_up_values_and_cached_news() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        add_cve(&c, "cve-2024-3094").unwrap();
        upsert_entity(&c, "domain", "evil.example.com", "evil[.]example.com").unwrap(); // from an earlier version
        news::ingest(
            &c,
            "krebs",
            "publication",
            &[news::ParsedEntry {
                title: "Actor reuses the Cobalt Strike beacon config".into(),
                url: "https://example.com/cs".into(),
                description: "Details inside.".into(),
                ..Default::default()
            }],
        )
        .unwrap();

        assert_eq!(search(&c, "2024-3094").unwrap().entities.len(), 1);
        assert_eq!(search(&c, "cve-2024").unwrap().entities.len(), 1, "matches the value as it was entered too");
        assert!(search(&c, "example.com").unwrap().entities.is_empty(), "values of other kinds from earlier versions are not shown");
        let r = search(&c, "cobalt strik").unwrap();
        assert_eq!(r.articles.len(), 1, "the last word is a prefix");
        assert!(search(&c, "   ").unwrap().entities.is_empty());
        // Hostile input must not error.
        assert!(search(&c, "\" OR 1=1 --").is_ok());
    }
}
