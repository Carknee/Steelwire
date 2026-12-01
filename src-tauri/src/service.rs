//! The logic behind every command the interface uses, as plain functions on `Shared`.
//! Two front doors call these and nothing else: the desktop window (Tauri commands in commands.rs) and the local
//! web interface (web/dispatch.rs). Keeping one implementation means both behave identically.

use crate::commands::{ApiKeyStatus, ArticleText, DashboardStats};
use crate::entities::{self as inv, *};
use crate::error::AppResult;
use crate::intel::{self, kev, LookupOutcome};
use crate::news::{categorize, refresh, sources, store};
use crate::ollama::{self, OllamaStatus};
use crate::search::{self, SearchResults};
use crate::settings::{self, Settings};
use crate::state::Shared;
use std::collections::BTreeMap;
use std::sync::Arc;

pub fn add_cve(s: &Shared, raw: String) -> AppResult<Entity> {
    inv::add_cve(&*s.db()?, &raw)
}

pub async fn lookup_cve(s: &Arc<Shared>, entity_id: i64) -> AppResult<Vec<LookupOutcome>> {
    intel::lookup_cve(s, entity_id).await
}

pub fn cve_history(s: &Shared, limit: Option<i64>) -> AppResult<Vec<HistoryItem>> {
    inv::history(&*s.db()?, limit.unwrap_or(30))
}

pub fn get_cve(s: &Shared, id: i64) -> AppResult<EntityDetail> {
    inv::get_entity(&*s.db()?, id)
}

pub fn delete_cve(s: &Shared, entity_id: i64) -> AppResult<()> {
    inv::delete_entity(&*s.db()?, entity_id)
}

pub fn clear_lookup_history(s: &Shared) -> AppResult<usize> {
    inv::clear_all(&*s.db()?)
}

pub fn search(s: &Shared, query: String) -> AppResult<SearchResults> {
    search::search(&*s.db()?, &query)
}

pub fn list_news_sources(s: &Shared) -> AppResult<Vec<sources::NewsSource>> {
    sources::list(&*s.db()?)
}

pub fn set_news_source_enabled(s: &Shared, id: String, enabled: bool) -> AppResult<()> {
    sources::set_enabled(&*s.db()?, &id, enabled)
}

/// Add a news source from a link to a site or its feed (the feed and its name are found automatically).
pub async fn add_news_source(s: &Arc<Shared>, link: String) -> AppResult<crate::news::discover::AddedSource> {
    crate::news::discover::add_from_link(s, &link).await
}

pub fn remove_news_source(s: &Shared, id: String) -> AppResult<()> {
    sources::remove_custom(&*s.db()?, &id)
}

pub fn news_categories() -> Vec<&'static str> {
    categorize::ALL.to_vec()
}

pub fn list_articles(s: &Shared, filter: store::ArticleFilter) -> AppResult<store::ArticlePage> {
    store::list_articles(&*s.db()?, &filter)
}

pub fn mark_articles_read(s: &Shared, ids: Vec<i64>, read: bool) -> AppResult<()> {
    store::set_read(&*s.db()?, &ids, read)
}

pub fn mark_all_read(s: &Shared, filter: store::ArticleFilter) -> AppResult<usize> {
    store::mark_all_read(&*s.db()?, &filter)
}

pub fn set_bookmark(s: &Shared, id: i64, bookmarked: bool) -> AppResult<()> {
    store::set_bookmark(&*s.db()?, id, bookmarked)
}

pub fn news_history(s: &Shared, source_id: Option<String>, limit: Option<i64>) -> AppResult<Vec<sources::RefreshRecord>> {
    sources::history(&*s.db()?, source_id.as_deref(), limit.unwrap_or(100))
}

pub async fn refresh_news(s: &Arc<Shared>, source_id: Option<String>) -> AppResult<refresh::RefreshSummary> {
    let shared = s.clone();
    let result = refresh::refresh(&shared, source_id, Some(progress_emitter(&shared))).await;
    progress_finished(&shared);
    let summary = result?;
    if !summary.already_running {
        shared.emit("news-updated", serde_json::json!(summary.new_articles));
        spawn_assist(&shared);
    }
    Ok(summary)
}

pub async fn sync_kev(s: &Arc<Shared>) -> AppResult<usize> {
    let shared = s.clone();
    intel::sync_kev(&shared).await
}

pub fn article_text(s: &Shared, id: i64) -> AppResult<ArticleText> {
    let (title, text, full) = store::article_text(&*s.db()?, id)?;
    Ok(ArticleText { title, text, full })
}

/// The newest News briefing (None until local AI has made one) and what the briefing is doing right now.
pub fn news_briefing(s: &Shared) -> AppResult<crate::ai::BriefingView> {
    crate::ai::briefing_view(s)
}

/// Start the background local-AI run (relevance, then the briefing) without waiting for it. It does nothing if one is
/// already running, and its AI parts wait quietly while Ollama isn't available.
pub fn spawn_assist(s: &Arc<Shared>) {
    tokio::spawn(crate::ai::background(s.clone()));
}

pub fn kev_status(s: &Shared) -> AppResult<kev::KevStatus> {
    kev::status(&*s.db()?)
}

pub fn suggest_cves(s: &Shared, query: String, limit: Option<usize>) -> AppResult<Vec<intel::suggest::CveSuggestion>> {
    intel::suggest::cve_suggestions(&*s.db()?, &query, limit.unwrap_or(8))
}

pub fn get_settings(s: &Shared) -> AppResult<Settings> {
    settings::load(&*s.db()?)
}

/// Save settings. A changed Relevant to Me list is checked again straight away, rather than at the next refresh.
pub fn update_settings(s: &Arc<Shared>, changes: BTreeMap<String, String>) -> AppResult<Settings> {
    let saved = settings::update(&*s.db()?, &changes)?;
    if changes.contains_key(settings::WATCHLIST) {
        spawn_assist(s);
    }
    Ok(saved)
}

pub fn relevance_status(s: &Shared) -> AppResult<crate::ai::RelevanceStatus> {
    crate::ai::relevance_status(s)
}

pub async fn ollama_status(s: &Arc<Shared>) -> AppResult<OllamaStatus> {
    let url = settings::load(&*s.db()?)?.ollama_url;
    Ok(ollama::status(&url).await)
}

/// Download one of the recommended models through the local Ollama, in the background. Progress, the finish and any
/// error arrive as `model-pull` events. When it finishes and no model is chosen yet, the new one is chosen, and the
/// briefing and Relevant to Me get a run.
pub fn pull_model(s: &Arc<Shared>, model: String) -> AppResult<()> {
    use std::sync::atomic::Ordering;
    if !ollama::RECOMMENDED.iter().any(|(m, _)| *m == model) {
        return crate::error::invalid("That model isn't one Steelwire offers to download");
    }
    let url = settings::load(&*s.db()?)?.ollama_url;
    if s.model_pulling.swap(true, Ordering::SeqCst) {
        return crate::error::invalid("A model is already downloading");
    }
    let shared = s.clone();
    tauri::async_runtime::spawn(async move {
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let result = ollama::pull(&url, &model, |p| {
            // a few updates a second is plenty for a progress bar
            if last.elapsed() >= std::time::Duration::from_millis(250) || p.status == "success" {
                last = std::time::Instant::now();
                shared
                    .emit("model-pull", serde_json::json!({ "model": model, "status": p.status, "completed": p.completed, "total": p.total, "running": true }));
            }
        })
        .await;
        shared.model_pulling.store(false, Ordering::SeqCst);
        match result {
            Ok(()) => {
                if let Ok(db) = shared.db() {
                    if settings::load(&db).map(|cfg| cfg.ollama_model.is_none()).unwrap_or(false) {
                        let _ = settings::update(&db, &BTreeMap::from([("ollama.model".to_string(), model.clone())]));
                    }
                }
                shared.emit("model-pull", serde_json::json!({ "model": model, "running": false, "done": true }));
                spawn_assist(&shared);
            }
            Err(e) => shared.emit("model-pull", serde_json::json!({ "model": model, "running": false, "error": e })),
        }
    });
    Ok(())
}

pub fn dashboard_stats(s: &Shared) -> AppResult<DashboardStats> {
    let db = s.db()?;
    Ok(DashboardStats {
        cves: inv::count(&db)?,
        unread_articles: db.query_row(
            "SELECT COUNT(*) FROM news_articles a JOIN news_sources s ON s.id = a.source_id WHERE s.enabled = 1 AND a.is_read = 0",
            [],
            |r| r.get(0),
        )?,
        last_news_refresh: db.query_row("SELECT MAX(finished_at) FROM news_refresh_history", [], |r| r.get(0))?,
        db_path: s.db_path.clone(),
    })
}

pub fn set_api_key(s: &Shared, service: String, key: String) -> AppResult<()> {
    crate::secrets::check_service(&service)?;
    let k = crate::secrets::validate_key(&key)?;
    s.secrets.set(&service, &k)
}

pub fn clear_api_key(s: &Shared, service: String) -> AppResult<()> {
    crate::secrets::check_service(&service)?;
    s.secrets.delete(&service)
}

pub fn api_key_status(s: &Shared) -> ApiKeyStatus {
    ApiKeyStatus { nvd: s.secrets.get(crate::secrets::NVD).is_some() }
}

/// Progress callback that tells the UI how many sources have finished (real numbers, not an animation).
pub fn progress_emitter(shared: &Arc<Shared>) -> refresh::ProgressFn {
    let shared = shared.clone();
    Arc::new(move |done, total| shared.emit("news-progress", serde_json::json!({ "done": done, "total": total, "running": true })))
}

pub fn progress_finished(shared: &Shared) {
    shared.emit("news-progress", serde_json::json!({ "done": 0, "total": 0, "running": false }));
}
