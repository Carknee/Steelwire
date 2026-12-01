//! SQLite connection, migrations and small shared helpers.

use crate::error::AppResult;
use rusqlite::Connection;
use std::path::Path;

/// Ordered migrations. `PRAGMA user_version` records how many have been applied.
/// Never edit an applied migration; append a new one.
const MIGRATIONS: &[&str] = &[
    MIGRATION_1,
    MIGRATION_2,
    MIGRATION_3,
    MIGRATION_4,
    MIGRATION_5,
    MIGRATION_6,
    MIGRATION_7,
    MIGRATION_8,
    MIGRATION_9,
    MIGRATION_10,
    MIGRATION_11,
    MIGRATION_12,
];

/// The first schema version whose migration deletes data. Opening an older database file that still holds data from
/// the removed features writes a backup copy first (see `backup_before_destructive_migration`).
const FIRST_DESTRUCTIVE_VERSION: usize = 6;

/// Relevance matches the model made before they had to quote the article and pass a second yes/no check: forget them
/// (only those) so their articles are checked again under the stricter rules. Keyword matches are untouched.
const MIGRATION_12: &str = "DELETE FROM article_relevance WHERE method = 'ai';";

/// Background local AI (see `ai.rs`): the news briefing (the last few kept) and which articles match the Relevant to Me
/// list. Relevance rows go with their article, and are cleared when the list changes.
const MIGRATION_11: &str = r#"
CREATE TABLE ai_briefings (
    id INTEGER PRIMARY KEY,
    created_at TEXT NOT NULL,
    model TEXT NOT NULL,
    article_count INTEGER NOT NULL,
    newest_retrieved_at TEXT NOT NULL,
    items TEXT NOT NULL
);
CREATE TABLE article_relevance (
    article_id INTEGER PRIMARY KEY REFERENCES news_articles(id) ON DELETE CASCADE,
    matched TEXT,
    method TEXT NOT NULL CHECK (method IN ('keyword', 'ai', 'none')),
    checked_at TEXT NOT NULL
);
CREATE INDEX idx_article_relevance_matched ON article_relevance(matched) WHERE matched IS NOT NULL;
"#;

/// Which indicator a source's finding is actually about (see `assessment.rs`): `direct` (this indicator itself),
/// `infrastructure` (malicious content the source saw hosted on this host or address) or `related` (a different
/// indicator). Existing URLhaus host listings are the only stored findings that are not about the indicator itself.
const MIGRATION_10: &str = r#"
ALTER TABLE observations ADD COLUMN scope TEXT NOT NULL DEFAULT 'direct' CHECK (scope IN ('direct', 'infrastructure', 'related'));
UPDATE observations SET scope = 'infrastructure'
 WHERE source_id = (SELECT id FROM sources WHERE key = 'urlhaus')
   AND summary LIKE 'URLhaus lists % malware URL(s) on this host%';
"#;

/// Structured facts per observation (the summary sentence and the raw response stay), and the sources added for
/// investigation enrichment.
const MIGRATION_9: &str = r#"
ALTER TABLE observations ADD COLUMN details TEXT;
INSERT OR IGNORE INTO sources (key, name, kind, url) VALUES
    ('dns', 'DNS over HTTPS (Cloudflare)', 'dns', 'https://developers.cloudflare.com/1.1.1.1/encryption/dns-over-https/'),
    ('asn', 'Team Cymru IP-to-ASN', 'network', 'https://www.team-cymru.com/ip-asn-mapping'),
    ('epss', 'FIRST EPSS (exploit prediction)', 'vulnerability_db', 'https://www.first.org/epss/'),
    ('hashlookup', 'CIRCL hashlookup', 'file_db', 'https://hashlookup.circl.lu');
"#;

/// Thirteen detailed news categories become six topics. Stored labels are remapped; "Breaking News" (a time window,
/// not a topic) and the vendor-name categories "Cloud Security" and "Network Security" are dropped.
const MIGRATION_8: &str = r#"
INSERT OR IGNORE INTO news_article_categories (article_id, category)
    SELECT article_id, CASE category
        WHEN 'Vulnerabilities and CVEs' THEN 'Vulnerabilities'
        WHEN 'Exploits and Active Exploitation' THEN 'Vulnerabilities'
        WHEN 'Malware and Ransomware' THEN 'Malware'
        WHEN 'Threat Actors and APTs' THEN 'Threat Intelligence'
        WHEN 'Application Security' THEN 'Security Research'
        WHEN 'AI Security' THEN 'Security Research'
        WHEN 'Research and Technical Analysis' THEN 'Security Research'
        WHEN 'Official Advisories' THEN 'Industry & Advisories'
        WHEN 'Privacy and Policy' THEN 'Industry & Advisories'
    END
    FROM news_article_categories
    WHERE category IN ('Vulnerabilities and CVEs', 'Exploits and Active Exploitation', 'Malware and Ransomware', 'Threat Actors and APTs',
                       'Application Security', 'AI Security', 'Research and Technical Analysis', 'Official Advisories', 'Privacy and Policy');
DELETE FROM news_article_categories
    WHERE category NOT IN ('Vulnerabilities', 'Threat Intelligence', 'Malware', 'Data Breaches', 'Security Research', 'Industry & Advisories');
"#;

/// When you last investigated a value yourself. Values Steelwire stores along the way (name servers, a URL's host, a
/// parent domain) never get one, so history lists only what you asked about. Backfilled from the lookup log.
const MIGRATION_7: &str = r#"
ALTER TABLE entities ADD COLUMN last_investigated_at TEXT;
UPDATE entities SET last_investigated_at = (SELECT MAX(l.created_at) FROM lookup_history l WHERE l.entity_id = entities.id);
CREATE INDEX idx_entities_investigated ON entities (last_investigated_at);
"#;

/// Remove the tables of the cut features: investigations (cases), notes and tags.
/// `ai_reports` referenced `investigations`, so it is rebuilt without that column; every AI output about a news
/// article is kept, the ones about a case are dropped with the case. The unused full-text indexes for notes and AI
/// output go too. Old `entities.analyst_verdict*` columns stay: they are harmless and removing them would mean
/// rebuilding the main indicator table.
const MIGRATION_6: &str = r#"
DROP TRIGGER IF EXISTS notes_ai;
DROP TRIGGER IF EXISTS notes_ad;
DROP TRIGGER IF EXISTS notes_au;
DROP TABLE IF EXISTS notes_fts;
DROP TABLE notes;
DROP TABLE entity_tags;
DROP TABLE investigation_tags;
DROP TABLE tags;
DROP TABLE investigation_entities;

DROP TRIGGER IF EXISTS ai_reports_ai;
DROP TRIGGER IF EXISTS ai_reports_ad;
DROP TABLE IF EXISTS ai_reports_fts;
CREATE TABLE ai_reports_v6 (
    id         INTEGER PRIMARY KEY,
    article_id INTEGER REFERENCES news_articles (id) ON DELETE CASCADE,
    model      TEXT NOT NULL,
    kind       TEXT NOT NULL,
    content    TEXT NOT NULL,
    question   TEXT,
    citations  TEXT NOT NULL DEFAULT '[]',
    warnings   TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL
);
INSERT INTO ai_reports_v6 (id, article_id, model, kind, content, question, citations, warnings, created_at)
    SELECT id, article_id, model, kind, content, question, citations, warnings, created_at FROM ai_reports
    WHERE investigation_id IS NULL OR article_id IS NOT NULL;
DROP TABLE ai_reports;
ALTER TABLE ai_reports_v6 RENAME TO ai_reports;
CREATE INDEX idx_ai_reports_article ON ai_reports (article_id);

DROP TABLE investigations;
"#;

/// The article text a feed itself supplies (content:encoded and similar), kept for in-app quick reads. Never fetched from publisher sites.
const MIGRATION_5: &str = r#"
ALTER TABLE news_articles ADD COLUMN body TEXT;
"#;

const MIGRATION_4: &str = r#"
INSERT INTO sources (key, name, kind, url) VALUES
    ('nvd', 'NIST National Vulnerability Database', 'vulnerability_db', 'https://nvd.nist.gov'),
    ('crtsh', 'Certificate Transparency (crt.sh)', 'ct_log', 'https://crt.sh'),
    ('urlhaus', 'abuse.ch URLhaus', 'threat_feed', 'https://urlhaus.abuse.ch'),
    ('threatfox', 'abuse.ch ThreatFox', 'threat_feed', 'https://threatfox.abuse.ch'),
    ('malwarebazaar', 'abuse.ch MalwareBazaar', 'threat_feed', 'https://bazaar.abuse.ch');
"#;

/// AI output keeps its provenance: model, the question asked, which article it concerns, and the checks run on it.
const MIGRATION_3: &str = r#"
ALTER TABLE ai_reports ADD COLUMN article_id INTEGER REFERENCES news_articles (id) ON DELETE CASCADE;
ALTER TABLE ai_reports ADD COLUMN question TEXT;
ALTER TABLE ai_reports ADD COLUMN citations TEXT NOT NULL DEFAULT '[]';
ALTER TABLE ai_reports ADD COLUMN warnings TEXT NOT NULL DEFAULT '[]';
INSERT INTO sources (key, name, kind, url) VALUES ('ollama', 'Local AI (Ollama)', 'ai', NULL);
"#;

/// Analyst conclusions live on their own columns, never mixed with source-reported data.
const MIGRATION_2: &str = r#"
ALTER TABLE entities ADD COLUMN analyst_verdict TEXT CHECK (analyst_verdict IN ('malicious','suspicious','benign','unknown'));
ALTER TABLE entities ADD COLUMN analyst_verdict_at TEXT;
INSERT INTO sources (key, name, kind, url) VALUES
    ('news', 'News article (unverified third-party reporting)', 'news', NULL);
"#;

const MIGRATION_1: &str = r#"
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE sources (
    id         INTEGER PRIMARY KEY,
    key        TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    kind       TEXT NOT NULL,
    url        TEXT
);

CREATE TABLE investigations (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','in_progress','closed')),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- `value` is the normalized identifier; `original` is the first representation the analyst supplied.
CREATE TABLE entities (
    id         INTEGER PRIMARY KEY,
    type       TEXT NOT NULL,
    value      TEXT NOT NULL,
    original   TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE (type, value)
);
CREATE INDEX idx_entities_value ON entities (value);

CREATE TABLE investigation_entities (
    investigation_id INTEGER NOT NULL REFERENCES investigations (id) ON DELETE CASCADE,
    entity_id        INTEGER NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    added_at         TEXT NOT NULL,
    PRIMARY KEY (investigation_id, entity_id)
);
CREATE INDEX idx_inv_entities_entity ON investigation_entities (entity_id);

-- Source-reported facts. Never mixed with Steelwire's own assessments.
CREATE TABLE observations (
    id                      INTEGER PRIMARY KEY,
    entity_id               INTEGER NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    source_id               INTEGER NOT NULL REFERENCES sources (id),
    kind                    TEXT NOT NULL,
    summary                 TEXT NOT NULL,
    normalized_value        TEXT,
    reported_classification TEXT,
    reported_confidence     INTEGER,
    observed_at             TEXT,
    imported_at             TEXT NOT NULL,
    source_ref              TEXT,
    raw                     TEXT
);
CREATE INDEX idx_observations_entity ON observations (entity_id, imported_at);

CREATE TABLE relationships (
    id             INTEGER PRIMARY KEY,
    from_entity_id INTEGER NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    to_entity_id   INTEGER NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    rel_type       TEXT NOT NULL,
    provenance     TEXT NOT NULL CHECK (provenance IN ('observed','inferred','analyst')),
    source_id      INTEGER REFERENCES sources (id),
    observation_id INTEGER REFERENCES observations (id) ON DELETE SET NULL,
    created_at     TEXT NOT NULL,
    UNIQUE (from_entity_id, to_entity_id, rel_type, provenance)
);
CREATE INDEX idx_relationships_to ON relationships (to_entity_id);

CREATE TABLE notes (
    id               INTEGER PRIMARY KEY,
    investigation_id INTEGER REFERENCES investigations (id) ON DELETE CASCADE,
    entity_id        INTEGER REFERENCES entities (id) ON DELETE CASCADE,
    body             TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    CHECK (investigation_id IS NOT NULL OR entity_id IS NOT NULL)
);
CREATE INDEX idx_notes_investigation ON notes (investigation_id);
CREATE INDEX idx_notes_entity ON notes (entity_id);

CREATE TABLE tags (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE entity_tags (
    entity_id INTEGER NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    tag_id    INTEGER NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (entity_id, tag_id)
);
CREATE TABLE investigation_tags (
    investigation_id INTEGER NOT NULL REFERENCES investigations (id) ON DELETE CASCADE,
    tag_id           INTEGER NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (investigation_id, tag_id)
);

CREATE TABLE lookup_history (
    id         INTEGER PRIMARY KEY,
    entity_id  INTEGER NOT NULL REFERENCES entities (id) ON DELETE CASCADE,
    source_id  INTEGER NOT NULL REFERENCES sources (id),
    status     TEXT NOT NULL CHECK (status IN ('ok','empty','error')),
    message    TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_lookup_entity ON lookup_history (entity_id, created_at);

-- AI output is always stored as AI-generated content, separate from evidence.
CREATE TABLE ai_reports (
    id               INTEGER PRIMARY KEY,
    investigation_id INTEGER REFERENCES investigations (id) ON DELETE CASCADE,
    model            TEXT NOT NULL,
    kind             TEXT NOT NULL,
    content          TEXT NOT NULL,
    created_at       TEXT NOT NULL
);

-- Cached CISA Known Exploited Vulnerabilities catalog (keyless public source).
CREATE TABLE kev_entries (
    cve_id            TEXT PRIMARY KEY,
    vendor            TEXT,
    product           TEXT,
    name              TEXT,
    date_added        TEXT,
    short_description TEXT,
    required_action   TEXT,
    due_date          TEXT,
    ransomware_use    TEXT,
    notes             TEXT,
    raw               TEXT NOT NULL,
    fetched_at        TEXT NOT NULL
);

CREATE TABLE news_sources (
    id                   TEXT PRIMARY KEY,
    name                 TEXT NOT NULL,
    feed_url             TEXT NOT NULL,
    site_url             TEXT NOT NULL,
    kind                 TEXT NOT NULL DEFAULT 'publication',
    official             INTEGER NOT NULL DEFAULT 0,
    builtin              INTEGER NOT NULL DEFAULT 0,
    enabled              INTEGER NOT NULL DEFAULT 1,
    etag                 TEXT,
    last_modified        TEXT,
    last_attempt_at      TEXT,
    last_success_at      TEXT,
    last_error           TEXT,
    consecutive_failures INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE news_articles (
    id             INTEGER PRIMARY KEY,
    source_id      TEXT NOT NULL REFERENCES news_sources (id) ON DELETE CASCADE,
    title          TEXT NOT NULL,
    url            TEXT NOT NULL,
    canonical_url  TEXT NOT NULL UNIQUE,
    description    TEXT NOT NULL DEFAULT '',
    author         TEXT,
    published_at   TEXT,
    retrieved_at   TEXT NOT NULL,
    sort_at        TEXT NOT NULL,
    feed_tags      TEXT NOT NULL DEFAULT '[]',
    highlight      TEXT,
    cves           TEXT NOT NULL DEFAULT '[]',
    is_read        INTEGER NOT NULL DEFAULT 0,
    is_bookmarked  INTEGER NOT NULL DEFAULT 0,
    bookmarked_at  TEXT,
    ai_summary     TEXT
);
CREATE INDEX idx_news_sort ON news_articles (sort_at DESC);
CREATE INDEX idx_news_source ON news_articles (source_id, sort_at DESC);

-- Same story reported by several feeds keeps one article and multiple references.
CREATE TABLE news_article_refs (
    article_id INTEGER NOT NULL REFERENCES news_articles (id) ON DELETE CASCADE,
    source_id  TEXT NOT NULL REFERENCES news_sources (id) ON DELETE CASCADE,
    url        TEXT NOT NULL,
    guid       TEXT,
    seen_at    TEXT NOT NULL,
    PRIMARY KEY (article_id, source_id)
);

-- Steelwire's own keyword/metadata classification (distinct from publisher feed tags).
CREATE TABLE news_article_categories (
    article_id INTEGER NOT NULL REFERENCES news_articles (id) ON DELETE CASCADE,
    category   TEXT NOT NULL,
    PRIMARY KEY (article_id, category)
);
CREATE INDEX idx_news_categories ON news_article_categories (category);

CREATE TABLE news_refresh_history (
    id           INTEGER PRIMARY KEY,
    source_id    TEXT NOT NULL REFERENCES news_sources (id) ON DELETE CASCADE,
    started_at   TEXT NOT NULL,
    finished_at  TEXT NOT NULL,
    status       TEXT NOT NULL CHECK (status IN ('ok','not_modified','error')),
    new_articles INTEGER NOT NULL DEFAULT 0,
    message      TEXT
);
CREATE INDEX idx_refresh_history ON news_refresh_history (source_id, finished_at DESC);

-- Full-text search (FTS5), kept in sync by triggers.
CREATE VIRTUAL TABLE notes_fts USING fts5 (body, content='notes', content_rowid='id');
CREATE TRIGGER notes_ai AFTER INSERT ON notes BEGIN
    INSERT INTO notes_fts (rowid, body) VALUES (new.id, new.body);
END;
CREATE TRIGGER notes_ad AFTER DELETE ON notes BEGIN
    INSERT INTO notes_fts (notes_fts, rowid, body) VALUES ('delete', old.id, old.body);
END;
CREATE TRIGGER notes_au AFTER UPDATE ON notes BEGIN
    INSERT INTO notes_fts (notes_fts, rowid, body) VALUES ('delete', old.id, old.body);
    INSERT INTO notes_fts (rowid, body) VALUES (new.id, new.body);
END;

CREATE VIRTUAL TABLE news_fts USING fts5 (title, description, content='news_articles', content_rowid='id');
CREATE TRIGGER news_ai AFTER INSERT ON news_articles BEGIN
    INSERT INTO news_fts (rowid, title, description) VALUES (new.id, new.title, new.description);
END;
CREATE TRIGGER news_ad AFTER DELETE ON news_articles BEGIN
    INSERT INTO news_fts (news_fts, rowid, title, description) VALUES ('delete', old.id, old.title, old.description);
END;
CREATE TRIGGER news_au AFTER UPDATE OF title, description ON news_articles BEGIN
    INSERT INTO news_fts (news_fts, rowid, title, description) VALUES ('delete', old.id, old.title, old.description);
    INSERT INTO news_fts (rowid, title, description) VALUES (new.id, new.title, new.description);
END;

CREATE VIRTUAL TABLE ai_reports_fts USING fts5 (content, content='ai_reports', content_rowid='id');
CREATE TRIGGER ai_reports_ai AFTER INSERT ON ai_reports BEGIN
    INSERT INTO ai_reports_fts (rowid, content) VALUES (new.id, new.content);
END;
CREATE TRIGGER ai_reports_ad AFTER DELETE ON ai_reports BEGIN
    INSERT INTO ai_reports_fts (ai_reports_fts, rowid, content) VALUES ('delete', old.id, old.content);
END;

INSERT INTO sources (key, name, kind, url) VALUES
    ('analyst',  'Analyst (manual)',                   'manual',   NULL),
    ('import',   'Imported data',                      'import',   NULL),
    ('rdap',     'RDAP (rdap.org bootstrap)',          'registry', 'https://rdap.org'),
    ('cisa_kev', 'CISA Known Exploited Vulnerabilities', 'threat_feed', 'https://www.cisa.gov/known-exploited-vulnerabilities-catalog');
"#;

pub fn open(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    backup_before_destructive_migration(&conn, path)?;
    init(&conn)?;
    Ok(conn)
}

/// The database file, in Steelwire's data folder.
pub const FILE: &str = "steelwire.db";

fn version(conn: &Connection) -> AppResult<usize> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize)
}

/// Where the pre-migration copy goes: next to the database, named after the version it protects against.
pub fn backup_path(db: &Path) -> std::path::PathBuf {
    db.with_file_name(format!("steelwire-backup-before-v{FIRST_DESTRUCTIVE_VERSION}.db"))
}

/// Before a migration that deletes the removed features' tables, copy the whole database to a side file, but only
/// when those tables still hold something. An existing backup is never overwritten. If the copy cannot be written the
/// upgrade stops, rather than delete data with no copy.
fn backup_before_destructive_migration(conn: &Connection, path: &Path) -> AppResult<()> {
    let v = version(conn)?;
    if v == 0 || v >= FIRST_DESTRUCTIVE_VERSION {
        return Ok(());
    }
    let has_case_data: bool =
        conn.query_row("SELECT EXISTS(SELECT 1 FROM investigations) OR EXISTS(SELECT 1 FROM notes) OR EXISTS(SELECT 1 FROM tags)", [], |r| r.get(0))?;
    let dest = backup_path(path);
    if !has_case_data || dest.exists() {
        return Ok(());
    }
    conn.execute("VACUUM INTO ?1", [dest.to_string_lossy()]).map_err(|e| {
        crate::error::AppError::Other(format!(
            "Steelwire needs to upgrade its database and first tried to save a backup copy to {}, which failed ({e}). Nothing was changed. Free some disk space and start Steelwire again.",
            dest.display()
        ))
    })?;
    Ok(())
}

#[cfg(test)]
pub fn open_memory() -> Connection {
    let conn = Connection::open_in_memory().expect("in-memory db");
    init(&conn).expect("init");
    conn
}

fn init(conn: &Connection) -> AppResult<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;")?;
    migrate(conn)
}

fn migrate(conn: &Connection) -> AppResult<()> {
    let current = version(conn)?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn source_id(conn: &Connection, key: &str) -> AppResult<i64> {
    Ok(conn.query_row("SELECT id FROM sources WHERE key = ?1", [key], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_and_are_idempotent() {
        let conn = open_memory();
        migrate(&conn).unwrap();
        let v = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
        assert_eq!(v, MIGRATIONS.len());
        assert!(source_id(&conn, "rdap").is_ok());
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("steelwire-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn data_survives_closing_and_reopening_the_database_file() {
        use crate::entities as inv;
        let dir = temp_dir("restart-test");
        let path = dir.join(FILE);
        {
            let c = open(&path).unwrap();
            crate::news::sources::seed(&c).unwrap();
            let e = inv::add_cve(&c, "cve-2024-3094").unwrap();
            inv::mark_investigated(&c, e.id).unwrap();
            crate::news::store::ingest(
                &c,
                "krebs",
                "publication",
                &[crate::news::store::ParsedEntry {
                    guid: Some("g".into()),
                    title: "Cached headline".into(),
                    url: "https://example.com/x".into(),
                    description: String::new(),
                    body: String::new(),
                    author: None,
                    published: None,
                    tags: vec![],
                }],
            )
            .unwrap();
        } // connection dropped = app closed
        let c = open(&path).unwrap(); // app restarted
        let list = inv::history(&c, 10).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].value, "CVE-2024-3094");
        assert_eq!(crate::search::search(&c, "headline").unwrap().articles.len(), 1);
        assert!(!backup_path(&path).exists(), "a new database needs no backup");
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A version-5 database as the previous release left it, with case data from the removed features.
    fn v5_file_with_case_data(path: &Path) {
        let c = Connection::open(path).unwrap();
        c.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for m in &MIGRATIONS[..5] {
            c.execute_batch(m).unwrap();
        }
        c.execute_batch("PRAGMA user_version = 5;").unwrap();
        crate::news::sources::seed(&c).unwrap();
        c.execute_batch(
            "INSERT INTO investigations (id, name, created_at, updated_at) VALUES (1, 'Old case', 't', 't');
             INSERT INTO entities (id, type, value, original, created_at) VALUES (1, 'domain', 'example.com', 'example.com', 't');
             INSERT INTO investigation_entities VALUES (1, 1, 't');
             INSERT INTO lookup_history (entity_id, source_id, status, message, created_at) VALUES (1, (SELECT id FROM sources WHERE key = 'rdap'), 'ok', 'm', '2026-01-02T00:00:00Z');
             INSERT INTO notes (investigation_id, body, created_at, updated_at) VALUES (1, 'my case note', 't', 't');
             INSERT INTO tags (name) VALUES ('c2'); INSERT INTO entity_tags VALUES (1, 1);
             INSERT INTO news_articles (id, source_id, title, url, canonical_url, retrieved_at, sort_at) VALUES (7, 'krebs', 'h', 'https://e.com/a', 'https://e.com/a', 't', 't');
             INSERT INTO ai_reports (investigation_id, article_id, model, kind, content, created_at) VALUES (NULL, 7, 'm', 'article_quickread', 'kept', 't');
             INSERT INTO ai_reports (investigation_id, article_id, model, kind, content, created_at) VALUES (1, NULL, 'm', 'investigation_summary', 'case only', 't');",
        )
        .unwrap();
    }

    #[test]
    fn upgrading_to_v6_backs_up_case_data_then_removes_the_cut_tables_and_keeps_the_rest() {
        let dir = temp_dir("v6-upgrade");
        let path = dir.join(FILE);
        v5_file_with_case_data(&path);

        let c = open(&path).unwrap();
        assert_eq!(version(&c).unwrap(), MIGRATIONS.len());
        for gone in ["investigations", "investigation_entities", "notes", "notes_fts", "tags", "entity_tags", "investigation_tags", "ai_reports_fts"] {
            let n: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = ?1", [gone], |r| r.get(0)).unwrap();
            assert_eq!(n, 0, "{gone} should be gone");
        }
        // what the app still uses is intact
        let v: String = c.query_row("SELECT value FROM entities WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "example.com");
        let inv_at: Option<String> = c.query_row("SELECT last_investigated_at FROM entities WHERE id = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(inv_at.as_deref(), Some("2026-01-02T00:00:00Z"), "v7 backfills history from the lookup log");
        let kept: Vec<String> = c.prepare("SELECT content FROM ai_reports").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(kept, vec!["kept"], "article AI output survives, case-only output goes with the case");
        // and still behaves: cascade from the article, schema integrity, foreign keys
        c.execute("DELETE FROM news_articles WHERE id = 7", []).unwrap();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM ai_reports", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
        drop(c);

        // the copy holds the old case data, untouched
        let b = Connection::open(backup_path(&path)).unwrap();
        assert_eq!(version(&b).unwrap(), 5);
        let note: String = b.query_row("SELECT body FROM notes", [], |r| r.get(0)).unwrap();
        assert_eq!(note, "my case note");
        drop(b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_existing_backup_is_never_overwritten_and_empty_case_tables_need_none() {
        let dir = temp_dir("v6-backup-rules");
        let path = dir.join(FILE);
        v5_file_with_case_data(&path);
        std::fs::write(backup_path(&path), b"earlier backup").unwrap();
        drop(open(&path).unwrap());
        assert_eq!(std::fs::read(backup_path(&path)).unwrap(), b"earlier backup");

        let dir2 = temp_dir("v6-no-case-data");
        let path2 = dir2.join(FILE);
        {
            let c = Connection::open(&path2).unwrap();
            for m in &MIGRATIONS[..5] {
                c.execute_batch(m).unwrap();
            }
            c.execute_batch("PRAGMA user_version = 5;").unwrap();
        }
        drop(open(&path2).unwrap());
        assert!(!backup_path(&path2).exists(), "nothing to preserve, so no backup file");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// Developer aid: print row counts of a real database without modifying it.
    /// PowerShell: $env:STEELWIRE_DB="$env:APPDATA\io.github.carknee.steelwire\steelwire.db"; cargo test inspect_ -- --ignored --nocapture
    #[test]
    #[ignore = "reads the database named by STEELWIRE_DB"]
    fn inspect_real_database() {
        let path = std::env::var("STEELWIRE_DB").expect("set STEELWIRE_DB");
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        for t in [
            "entities",
            "observations",
            "lookup_history",
            "ai_reports",
            "news_sources",
            "news_articles",
            "news_article_refs",
            "news_refresh_history",
            "kev_entries",
        ] {
            let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0)).unwrap();
            println!("{t:<24}{n}");
        }
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        println!("schema version          {v}");
        let mut stmt = conn
            .prepare(
                "SELECT s.name, COUNT(a.id), s.last_error FROM news_sources s LEFT JOIN news_articles a ON a.source_id = s.id GROUP BY s.id ORDER BY 2 DESC",
            )
            .unwrap();
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<String>>(2)?))).unwrap() {
            let (n, c, e) = row.unwrap();
            println!("  {n:<38}{c:<5}{}", e.unwrap_or_default());
        }
    }

    /// Developer aid: upgrade a COPY of a real database and check it. The original file is only read.
    /// PowerShell: $env:STEELWIRE_DB="$env:APPDATA\io.github.carknee.steelwire\steelwire.db"; cargo test upgrade_a_copy -- --ignored --nocapture
    #[test]
    #[ignore = "copies the database named by STEELWIRE_DB"]
    fn upgrade_a_copy_of_a_real_database() {
        let src = std::path::PathBuf::from(std::env::var("STEELWIRE_DB").expect("set STEELWIRE_DB"));
        let dir = temp_dir("real-copy");
        let path = dir.join(FILE);
        {
            // a consistent snapshot even if the app is running (WAL included)
            let live = Connection::open_with_flags(&src, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            live.execute("VACUUM INTO ?1", [path.to_string_lossy()]).unwrap();
        }
        let count = |c: &Connection, t: &str| -> i64 { c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0)).unwrap_or(-1) };
        let before = Connection::open(&path).unwrap();
        let v0 = version(&before).unwrap();
        let keep = ["entities", "observations", "relationships", "lookup_history", "news_articles", "news_sources", "kev_entries", "settings"];
        let counts: Vec<i64> = keep.iter().map(|t| count(&before, t)).collect();
        let ai_articles: i64 = before.query_row("SELECT COUNT(*) FROM ai_reports WHERE article_id IS NOT NULL", [], |r| r.get(0)).unwrap();
        println!("schema v{v0}; investigations {}, notes {}, tags {}", count(&before, "investigations"), count(&before, "notes"), count(&before, "tags"));
        drop(before);

        let c = open(&path).unwrap();
        println!("upgraded to v{}; backup written: {}", version(&c).unwrap(), backup_path(&path).exists());
        for (t, n) in keep.iter().zip(&counts) {
            println!("  {t:<16}{n:>7} -> {}", count(&c, t));
            assert_eq!(count(&c, t), *n, "{t} must keep every row");
        }
        let ai_after: i64 = c.query_row("SELECT COUNT(*) FROM ai_reports WHERE article_id IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(ai_after, ai_articles, "every article AI output kept");
        assert_eq!(c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v12_forgets_only_the_models_relevance_matches() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for m in &MIGRATIONS[..11] {
            conn.execute_batch(m).unwrap();
        }
        conn.execute_batch("PRAGMA user_version = 11;").unwrap();
        crate::news::sources::seed(&conn).unwrap();
        for id in 1..=3 {
            conn.execute(
                "INSERT INTO news_articles (id, source_id, title, url, canonical_url, retrieved_at, sort_at) VALUES (?1, 'krebs', 't', 'https://e.com/' || ?1, 'https://e.com/' || ?1, 't', 't')",
                [id],
            )
            .unwrap();
        }
        conn.execute_batch("INSERT INTO article_relevance VALUES (1, 'USBank', 'ai', 't'), (2, 'Chrome', 'keyword', 't'), (3, NULL, 'none', 't');").unwrap();
        migrate(&conn).unwrap();
        let left: Vec<(i64, String)> = conn
            .prepare("SELECT article_id, method FROM article_relevance ORDER BY article_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(left, vec![(2, "keyword".to_string()), (3, "none".to_string())]);
        let articles: i64 = conn.query_row("SELECT COUNT(*) FROM news_articles", [], |r| r.get(0)).unwrap();
        assert_eq!(articles, 3, "articles themselves are untouched");
    }

    #[test]
    fn v8_remaps_news_categories_to_the_six_topics() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for m in &MIGRATIONS[..7] {
            conn.execute_batch(m).unwrap();
        }
        conn.execute_batch("PRAGMA user_version = 7;").unwrap();
        crate::news::sources::seed(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO news_articles (id, source_id, title, url, canonical_url, retrieved_at, sort_at) VALUES (1, 'krebs', 't', 'https://e.com/1', 'https://e.com/1', 't', 't');
             INSERT INTO news_article_categories VALUES (1, 'Vulnerabilities and CVEs'), (1, 'Exploits and Active Exploitation'), (1, 'Breaking News'),
                 (1, 'Network Security'), (1, 'Data Breaches'), (1, 'Privacy and Policy');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let mut cats: Vec<String> = conn
            .prepare("SELECT category FROM news_article_categories ORDER BY category")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        cats.sort();
        assert_eq!(cats, vec!["Data Breaches", "Industry & Advisories", "Vulnerabilities"]);
        for c in &cats {
            assert!(crate::news::categorize::ALL.contains(&c.as_str()), "{c} is one of the six");
        }
    }

    #[test]
    fn existing_v1_database_upgrades_in_place_keeping_data() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute_batch(MIGRATION_1).unwrap();
        conn.execute_batch("PRAGMA user_version = 1;").unwrap();
        conn.execute("INSERT INTO entities (type, value, original, created_at) VALUES ('domain', 'example.com', 'example.com', 't')", []).unwrap();
        conn.execute("INSERT INTO ai_reports (model, kind, content, created_at, investigation_id) VALUES ('m', 'k', 'old', 't', NULL)", []).unwrap();
        migrate(&conn).unwrap();
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
        let verdict: Option<String> = conn.query_row("SELECT analyst_verdict FROM entities WHERE value = 'example.com'", [], |r| r.get(0)).unwrap();
        assert_eq!(verdict, None);
        let (c, w): (String, String) = conn.query_row("SELECT citations, warnings FROM ai_reports", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((c.as_str(), w.as_str()), ("[]", "[]"));
        assert!(source_id(&conn, "news").is_ok() && source_id(&conn, "ollama").is_ok());
        assert!(conn.execute("UPDATE entities SET analyst_verdict = 'bogus'", []).is_err(), "CHECK constraint applies");
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let conn = open_memory();
        let r = conn.execute("INSERT INTO observations (entity_id, source_id, kind, summary, imported_at) VALUES (999, 1, 'x', 'x', 'x')", []);
        assert!(r.is_err());
    }
    #[test]
    fn migration_10_marks_stored_host_listings_as_infrastructure() {
        let dir = temp_dir("v10-scope");
        let path = dir.join(FILE);
        {
            let c = Connection::open(&path).unwrap();
            for (n, m) in MIGRATIONS.iter().take(9).enumerate() {
                c.execute_batch(m).unwrap();
                c.execute_batch(&format!("PRAGMA user_version = {}", n + 1)).unwrap();
            }
            c.execute("INSERT INTO entities (type, value, original, created_at) VALUES ('domain', 'github.com', 'github.com', '2026-01-01T00:00:00Z')", [])
                .unwrap();
            for summary in
                ["URLhaus lists 62262 malware URL(s) on this host (99 of the listed sample online)", "URLhaus lists this URL as malware_download (online)"]
            {
                c.execute(
                    "INSERT INTO observations (entity_id, source_id, kind, summary, reported_classification, imported_at)
                     VALUES (1, (SELECT id FROM sources WHERE key = 'urlhaus'), 'threat_report', ?1, 'malicious', '2026-01-01T00:00:00Z')",
                    [summary],
                )
                .unwrap();
            }
        }
        let c = open(&path).unwrap();
        let scopes: Vec<String> =
            c.prepare("SELECT scope FROM observations ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert_eq!(scopes, vec!["infrastructure", "direct"]);
        assert!(c.execute("UPDATE observations SET scope = 'guess'", []).is_err(), "only the three scopes are allowed");
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
