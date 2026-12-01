//! Fetches enabled feeds with conditional requests, bounded concurrency and per-source error isolation.

use super::{sources, store};
use crate::db::now;
use crate::error::AppResult;
use crate::net::{self, FetchOptions, FEED_MAX_BYTES};
use crate::settings;
use crate::state::Shared;
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

const CONCURRENCY: usize = 4;
const STAGGER_MS: u64 = 250;

/// Called as `(sources_finished, sources_total)` after each source completes. Used for a real progress bar.
pub type ProgressFn = Arc<dyn Fn(usize, usize) + Send + Sync>;

#[derive(Debug, Default, Serialize)]
pub struct RefreshSummary {
    pub already_running: bool,
    pub attempted: usize,
    pub ok: usize,
    pub unchanged: usize,
    pub failed: usize,
    pub new_articles: usize,
    /// Old, unsaved articles removed by the retention setting after this refresh.
    pub pruned: usize,
    pub errors: Vec<SourceFailure>,
}

#[derive(Debug, Serialize)]
pub struct SourceFailure {
    pub source_id: String,
    pub source_name: String,
    pub message: String,
}

struct Target {
    id: String,
    name: String,
    feed_url: String,
    kind: String,
    etag: Option<String>,
    last_modified: Option<String>,
}

enum Outcome {
    Fetched { entries: Vec<store::ParsedEntry>, etag: Option<String>, last_modified: Option<String> },
    NotModified { etag: Option<String>, last_modified: Option<String> },
    Failed(String),
}

fn targets(conn: &rusqlite::Connection, only: Option<&str>) -> AppResult<Vec<Target>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, feed_url, kind, etag, last_modified FROM news_sources
         WHERE (?1 IS NULL AND enabled = 1) OR id = ?1 ORDER BY id",
    )?;
    let rows = stmt
        .query_map([only], |r| Ok(Target { id: r.get(0)?, name: r.get(1)?, feed_url: r.get(2)?, kind: r.get(3)?, etag: r.get(4)?, last_modified: r.get(5)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

async fn fetch_one(shared: &Shared, t: &Target) -> Outcome {
    let opts = FetchOptions {
        max_bytes: FEED_MAX_BYTES,
        etag: t.etag.clone(),
        last_modified: t.last_modified.clone(),
        accept: Some("application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.8, */*;q=0.5"),
        ..Default::default()
    };
    match net::fetch(&shared.http, &t.feed_url, &opts).await {
        Err(e) => Outcome::Failed(e.to_string()),
        Ok(f) if f.not_modified => Outcome::NotModified { etag: f.etag, last_modified: f.last_modified },
        Ok(f) => {
            let body = f.body;
            match tokio::task::spawn_blocking(move || store::parse_feed(&body)).await {
                Ok(Ok(entries)) => Outcome::Fetched { entries, etag: f.etag, last_modified: f.last_modified },
                Ok(Err(msg)) => Outcome::Failed(msg),
                Err(_) => Outcome::Failed("feed parser crashed".into()),
            }
        }
    }
}

/// Refresh all enabled sources, or just `only`. Only one refresh runs at a time.
pub async fn refresh(shared: &Arc<Shared>, only: Option<String>, progress: Option<ProgressFn>) -> AppResult<RefreshSummary> {
    if shared.news_refreshing.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return Ok(RefreshSummary { already_running: true, ..Default::default() });
    }
    let result = run(shared, only.as_deref(), progress).await;
    shared.news_refreshing.store(false, Ordering::Release);
    result
}

async fn run(shared: &Arc<Shared>, only: Option<&str>, progress: Option<ProgressFn>) -> AppResult<RefreshSummary> {
    let (targets, retention_days) = {
        let db = shared.db()?;
        (targets(&db, only)?, settings::load(&db)?.news_retention_days)
    };
    let oldest = store::retention_cutoff(retention_days, chrono::Utc::now());
    let mut summary = RefreshSummary { attempted: targets.len(), ..Default::default() };
    let total = targets.len();
    let mut finished = 0usize;
    if let Some(p) = &progress {
        p(0, total);
    }
    let sem = Arc::new(Semaphore::new(CONCURRENCY));
    let mut set = JoinSet::new();
    for (i, t) in targets.into_iter().enumerate() {
        let shared = shared.clone();
        let sem = sem.clone();
        set.spawn(async move {
            tokio::time::sleep(Duration::from_millis(STAGGER_MS * i as u64)).await;
            let _permit = sem.acquire_owned().await;
            let started = now();
            let outcome = fetch_one(&shared, &t).await;
            (t, started, outcome)
        });
    }
    while let Some(joined) = set.join_next().await {
        let Ok((t, started, outcome)) = joined else { continue };
        finished += 1;
        if let Some(p) = &progress {
            p(finished, total);
        }
        let db = shared.db()?;
        match outcome {
            Outcome::Fetched { entries, etag, last_modified } => match store::ingest_since(&db, &t.id, &t.kind, &entries, oldest) {
                Ok(n) => {
                    sources::record_attempt(&db, &t.id, &started, "ok", n, None, etag.as_deref(), last_modified.as_deref())?;
                    summary.ok += 1;
                    summary.new_articles += n;
                }
                Err(e) => {
                    let msg = format!("could not store articles: {e}");
                    sources::record_attempt(&db, &t.id, &started, "error", 0, Some(&msg), None, None)?;
                    summary.failed += 1;
                    summary.errors.push(SourceFailure { source_id: t.id, source_name: t.name, message: msg });
                }
            },
            Outcome::NotModified { etag, last_modified } => {
                sources::record_attempt(&db, &t.id, &started, "not_modified", 0, None, etag.as_deref(), last_modified.as_deref())?;
                summary.unchanged += 1;
            }
            Outcome::Failed(msg) => {
                sources::record_attempt(&db, &t.id, &started, "error", 0, Some(&msg), None, None)?;
                summary.failed += 1;
                summary.errors.push(SourceFailure { source_id: t.id, source_name: t.name, message: msg });
            }
        }
    }
    summary.pruned = store::prune_old(&*shared.db()?, retention_days, chrono::Utc::now())?;
    Ok(summary)
}

/// True when auto-refresh is on and the last attempt is older than the configured interval.
pub fn is_due(conn: &rusqlite::Connection) -> AppResult<bool> {
    let s = settings::load(conn)?;
    if !s.news_auto_refresh {
        return Ok(false);
    }
    let last: Option<String> = conn.query_row("SELECT MAX(finished_at) FROM news_refresh_history", [], |r| r.get(0))?;
    let Some(last) = last.and_then(|l| chrono::DateTime::parse_from_rfc3339(&l).ok()) else { return Ok(true) };
    Ok(chrono::Utc::now().signed_duration_since(last) >= chrono::Duration::minutes(s.news_refresh_minutes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_memory;

    #[test]
    fn due_logic() {
        let c = open_memory();
        sources::seed(&c).unwrap();
        assert!(is_due(&c).unwrap(), "never refreshed -> due");
        sources::record_attempt(&c, "krebs", "t", "ok", 0, None, None, None).unwrap();
        assert!(!is_due(&c).unwrap(), "just refreshed -> not due");
        c.execute("UPDATE news_refresh_history SET finished_at = '2000-01-01T00:00:00Z'", []).unwrap();
        assert!(is_due(&c).unwrap());
        c.execute("INSERT INTO settings (key, value) VALUES ('news.auto_refresh', 'false')", []).unwrap();
        assert!(!is_due(&c).unwrap(), "auto refresh disabled");
    }

    /// Live network check of every built-in feed through the production HTTP client.
    /// Run with: cargo test live_ -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "uses the network"]
    async fn live_builtin_feeds_refresh() {
        let conn = open_memory();
        sources::seed(&conn).unwrap();
        let shared = Arc::new(Shared::new(conn, net::build_client().unwrap()));
        let summary = refresh(&shared, None, None).await.unwrap();
        println!("attempted={} ok={} failed={} new={}", summary.attempted, summary.ok, summary.failed, summary.new_articles);
        for e in &summary.errors {
            println!("FAILED {}: {}", e.source_name, e.message);
        }
        let db = shared.db().unwrap();
        for s in sources::list(&db).unwrap() {
            println!("{:<40} articles={:<4} err={:?}", s.name, s.article_count, s.last_error);
        }
        let page = store::list_articles(&db, &store::ArticleFilter { limit: Some(5), ..Default::default() }).unwrap();
        for a in page.articles {
            println!("{} | {} | {:?} | {:?}", a.published_at.unwrap_or_default(), a.title, a.categories, a.highlight);
        }
        assert!(summary.ok >= summary.attempted / 2, "most feeds should work");
    }

    #[tokio::test]
    async fn blocked_feed_url_is_recorded_as_failure_without_crashing() {
        let conn = open_memory();
        sources::seed(&conn).unwrap();
        // A feed pointing at a private address must be refused and recorded; other sources are unaffected.
        conn.execute("UPDATE news_sources SET enabled = 0", []).unwrap();
        conn.execute(
            "INSERT INTO news_sources (id, name, feed_url, site_url, kind, official, builtin, enabled) VALUES ('bad','Bad','https://127.0.0.1/feed','https://127.0.0.1','custom',0,0,1)",
            [],
        )
        .unwrap();
        let shared = Arc::new(Shared::new(conn, net::build_client().unwrap()));
        let summary = refresh(&shared, None, None).await.unwrap();
        assert_eq!(summary.attempted, 1);
        assert_eq!(summary.failed, 1);
        assert!(summary.errors[0].message.contains("blocked"));
        let db = shared.db().unwrap();
        let s = sources::list(&db).unwrap().into_iter().find(|s| s.id == "bad").unwrap();
        assert_eq!(s.consecutive_failures, 1);
        assert!(!shared.news_refreshing.load(Ordering::Acquire), "lock released");
    }
}
