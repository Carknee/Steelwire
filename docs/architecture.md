# Architecture

```
┌────────────────────────── Tauri 2 window (WebView2) ──────────────────────────┐
│ React + TypeScript UI  (src/)                                                 │
│   pages: News (landing) · CVE Lookup · Settings                               │
│   lib/cve.ts: reading the lookup field, and each source's record shape        │
└──────────────┬────────────────────────────────────────────────────────────────┘
               │ Tauri IPC (typed wrappers in src/api.ts) — no fs/shell/http plugins
┌──────────────▼────────────────────────────────────────────────────────────────┐
│ Rust core (src-tauri/src)                                                     │
│  commands.rs        thin IPC layer                                            │
│  entities.rs        looked-up CVEs (entities), what sources reported          │
│                     (observations), the lookup log                            │
│  service.rs         the logic both front doors call (window + web server)     │
│  indicators.rs      validate and normalize CVE ids                            │
│  search.rs          substring + FTS5 search                                   │
│  news/              sources · parse+dedupe+store · categorize · refresh       │
│  intel/             the CVE sources: kev, nvd, vuln (EPSS), clean             │
│                     (validation), suggest (type-ahead from local data)        │
│  ai.rs              optional local AI: briefing, Relevant to Me; never evidence │
│  web/               opt-in local web interface (allow-listed commands)        │
│  net.rs             hardened HTTP (SSRF/rebinding guard, limits)              │
│  ollama.rs          loopback-only status, models, chat, recommended downloads    │
│  db.rs, settings.rs, state.rs, error.rs                                       │
└──────────────┬────────────────────────────────────────────────────────────────┘
               │ rusqlite (bundled SQLite with FTS5), WAL, foreign keys
        %APPDATA%\io.github.carknee.steelwire\steelwire.db
```

## Decisions

- **Rust owns the database and all network access.** The frontend never sees a socket or a file handle. This keeps the Tauri capability list nearly empty.
- **One shared `Mutex<Connection>`.** A single local user and short queries make this simple and sufficient. Guards are never held across `.await`.
- **Domain modules take `&Connection`** and know nothing about Tauri, so everything is unit-tested against an in-memory database.
- **Migrations** are an ordered list of SQL scripts tracked with `PRAGMA user_version` (`db.rs`). Never edit an applied migration; append a new one.
- **No async DB, no ORM, no plugin framework, no graph DB.** Nothing speculative.

## Data model (see `db.rs` for the authoritative SQL)

- `entities` (unique on `(type, normalized value)`; `original` keeps the first spelling you typed). Steelwire now only creates, lists and shows `cve` rows; rows of other kinds from earlier versions stay untouched and hidden. The unused `analyst_verdict` columns are left from an earlier version.
- `observations` — *source-reported* facts: `source_id`, `kind`, `summary`, `normalized_value`, `reported_classification`, `reported_confidence`, `observed_at` (when the source says it was true), `imported_at` (when Steelwire collected it), `source_ref`, `raw`, and `details` (migration 9: the source's structured facts as validated, size-capped JSON, for example NVD's record or CISA's KEV entry). `scope` (migration 10) is no longer read.
- `relationships` — links between values from earlier versions; no longer written or read.
- `lookup_history` (every lookup outcome including empty and error). `ai_briefings` and `article_relevance` hold the background AI's results (see below); neither changes a lookup.
- News: `news_sources`, `news_articles` (unique `canonical_url`), `news_article_refs` (one article, many feeds), `news_article_categories` (Steelwire's classification, separate from publisher `feed_tags`), `news_refresh_history`.
- `kev_entries` — local copy of the CISA KEV catalog.
- `news_fts` is an FTS5 external-content index on headlines and excerpts, maintained by triggers.
- Migration 6 removed the tables of the cut case-file features (`investigations`, `notes`, `tags`, their joins and indexes). When an older database still holds rows in them, Steelwire first writes a full copy to `steelwire-backup-before-v6.db` next to `steelwire.db`, and never overwrites an existing copy.

## News pipeline

1. Scheduler (`lib.rs`) wakes every minute; `refresh::is_due` compares the last attempt with the configured interval.
Custom sources are added from just a link (`news/discover.rs`): the link itself if it is a feed, else the RSS or Atom feeds its page announces in `<head>`, else a few common feed addresses, named after the feed's own title. At most a handful of requests, each through `net::fetch`; the page's HTML is only searched as text, never rendered or stored.

2. `refresh::refresh` takes enabled sources, runs up to 4 concurrently with a 250 ms start stagger, using ETag / Last-Modified. One failing source never affects the others; each outcome is written to `news_refresh_history` and the source row.
3. `store::parse_feed` (feed-rs) → plain-text title/excerpt, URL validation, tags, dates. `store::ingest` de-duplicates by `(source, guid)` then canonical URL (https, no tracking params/fragment, no trailing slash), classifies with `categorize`, and records every feed that carried the story.
4. Publication time is stored separately from retrieval time. Future-dated items are not trusted (ordering falls back to retrieval time and the UI shows “retrieved”).
5. Topics and the *exploitation reported* flag are transparent keyword rules (`news/categorize.rs`): a rule needs a strong keyword, or a weaker one in the headline, or two distinct weaker ones in the excerpt. Several detailed rules feed each of the six topics (migration 8 remapped older labels). The flag means exploitation is *mentioned*, not confirmed; the separate red "CISA KEV" mark on a CVE comes from the local known-exploited list. Both are labelled as Steelwire's own classification and kept apart from publisher tags.

## Retention and duplicates

- After each refresh (and once at start), articles older than *Settings › News › Keep news for* (default 90 days; "Keep everything" turns it off) are removed. Saved articles are never removed. Entries older than the window are not re-imported from feeds that still list them.
- A story is one article when the canonical URL or the feed's GUID matches, or when another feed published a headline that `store::same_headline` judges the same within 48 hours: at least five significant words each, identical numbers (CVE ids, versions, counts) and at least 80% of words in common. A shared CVE or topic is never enough, and a feed's own articles are never merged with each other.

## Background local AI

After every refresh (and once at start) `ai::background` runs once, never twice at a time (`Shared::ai_busy`):

1. **Relevant to Me.** Articles from the last 3 days not yet checked against the list (`settings.watchlist`) get a keyword pass first (whole words, so "Chrome" never matches "Chromebook"). With a model available, the rest go to it in batches of 12, as JSON with a schema. A match it suggests must quote the words in the article that name the item, and those words must really be there. It then has to pass a one-article yes/no question, because small models over-match when picking from a list. Results land in `article_relevance` (`keyword`, `ai` or `none`). Without Ollama, keyword matches still work and the rest wait for the next run. Changing the list clears the table so everything is checked again.
2. **Today's Briefing.** When new headlines arrived since the last one, the last 24 hours (up to 60, the most widely carried first) are grouped by the model into at most 6 stories, each citing its articles. Every id is checked, and a line naming a CVE, address, hash or domain absent from its own articles is dropped. The last 5 briefings are kept in `ai_briefings`.

Saving a new Relevant to Me list starts a run straight away; a run asked for while one is going is remembered (`Shared::ai_rerun`) and happens when it finishes. While the relevance check has articles to go through, `Shared::relevance_checking` is set and `relevance-status` is emitted, so the Relevant to Me view shows "Fetching New Articles" instead of looking empty (`relevance_status`).

It emits `assist-updated` when anything changed. The briefing's progress lives in memory (`Shared::briefing`: gathering, and when the last check found nothing new), is returned with the briefing by `news_briefing`, and each change emits `briefing-status` so the News card can say "Gathering Brief" or "No New Stories". Neither result changes a CVE lookup. `ai_reports` holds AI output from earlier versions and is no longer written.

## Lookup flow

`intel::lookup_cve` refuses anything but a CVE, then asks CISA KEV (matched against the local catalog, refreshed at most every 12 hours), NIST NVD and FIRST EPSS concurrently (`tokio::join!`). Each request happens outside any DB lock; then observations and `lookup_history` are stored in a short write. Identical results (same source, kind, summary and details) are not stored twice. Every parser validates and caps what it keeps (`intel/clean.rs`); a malformed answer becomes that source's `error` outcome. Outcomes are `ok`, `empty` or `error`, and the page never presents a failure as "no record".

`entities::get_entity` also matches the CVE's vendor, product and description against the Relevant to Me list (whole words, the same rule the news uses) for the result's badge. There is no verdict engine: the result shows the sources' own facts (CVSS, the KEV listing, the EPSS estimate) side by side.

## Web interface

`web/` is an opt-in axum server on `127.0.0.1` that serves the same frontend and runs the same `service.rs` functions through an explicit command allow-list (`web/dispatch.rs`). Requests that arrive through an allowed private-network name (Tailscale) are read-only. The safety model is in `docs/security.md`.

## Frontend

Plain React state, with no router or state library. `context.tsx` provides navigation and a `dataVersion` counter that triggers reloads after changes. A hidden workspace keeps the version it last showed, so its lists don't reload behind the scenes and catch up once when shown; each workspace is memoized and renders again only when its own context changes. Window-wide state (feeds, settings, CISA's catalog, Ollama) is loaded once by `useSystemStatus` and shared, and the dashboard figures are trimmed to the four the window shows. `transport.ts` sends each call over Tauri IPC in the desktop window, or to the local web server in a browser. `src/dev/mockBackend.ts` is a labelled sample backend used only by the Vite dev server in a normal browser.
