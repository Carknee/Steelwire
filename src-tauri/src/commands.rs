//! Tauri IPC commands. Thin wrappers: validation and logic live in the domain modules.

use crate::entities::*;
use crate::error::{invalid, AppResult};
use crate::intel::{self, kev, LookupOutcome};
use crate::news::{refresh, sources, store};
use crate::ollama::OllamaStatus;
use crate::search::SearchResults;
use crate::settings::{self, Settings};
use crate::state::Shared;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

type S<'a> = State<'a, Arc<Shared>>;
use crate::service;

// ---------- CVE lookups and search ----------

#[tauri::command]
pub fn add_cve(s: S, raw: String) -> AppResult<Entity> {
    service::add_cve(&s, raw)
}

#[tauri::command]
pub async fn lookup_cve(s: S<'_>, entity_id: i64) -> AppResult<Vec<LookupOutcome>> {
    service::lookup_cve(&s, entity_id).await
}

#[tauri::command]
pub fn cve_history(s: S, limit: Option<i64>) -> AppResult<Vec<HistoryItem>> {
    service::cve_history(&s, limit)
}

#[tauri::command]
pub fn get_cve(s: S, id: i64) -> AppResult<EntityDetail> {
    service::get_cve(&s, id)
}

#[tauri::command]
pub fn delete_cve(s: S, entity_id: i64) -> AppResult<()> {
    service::delete_cve(&s, entity_id)
}

#[tauri::command]
pub fn clear_lookup_history(s: S) -> AppResult<usize> {
    service::clear_lookup_history(&s)
}

#[tauri::command]
pub fn search(s: S, query: String) -> AppResult<SearchResults> {
    service::search(&s, query)
}

// ---------- news ----------

#[tauri::command]
pub fn list_news_sources(s: S) -> AppResult<Vec<sources::NewsSource>> {
    service::list_news_sources(&s)
}

#[tauri::command]
pub fn set_news_source_enabled(s: S, id: String, enabled: bool) -> AppResult<()> {
    service::set_news_source_enabled(&s, id, enabled)
}

#[tauri::command]
pub async fn add_news_source(s: S<'_>, link: String) -> AppResult<crate::news::discover::AddedSource> {
    service::add_news_source(&s, link).await
}

#[tauri::command]
pub fn remove_news_source(s: S, id: String) -> AppResult<()> {
    service::remove_news_source(&s, id)
}

#[tauri::command]
pub fn news_categories() -> Vec<&'static str> {
    service::news_categories()
}

#[tauri::command]
pub fn list_articles(s: S, filter: store::ArticleFilter) -> AppResult<store::ArticlePage> {
    service::list_articles(&s, filter)
}

#[tauri::command]
pub fn mark_articles_read(s: S, ids: Vec<i64>, read: bool) -> AppResult<()> {
    service::mark_articles_read(&s, ids, read)
}

#[tauri::command]
pub fn mark_all_read(s: S, filter: store::ArticleFilter) -> AppResult<usize> {
    service::mark_all_read(&s, filter)
}

#[tauri::command]
pub fn set_bookmark(s: S, id: i64, bookmarked: bool) -> AppResult<()> {
    service::set_bookmark(&s, id, bookmarked)
}

#[tauri::command]
pub fn news_history(s: S, source_id: Option<String>, limit: Option<i64>) -> AppResult<Vec<sources::RefreshRecord>> {
    service::news_history(&s, source_id, limit)
}

pub use crate::service::{progress_emitter, progress_finished};

#[tauri::command]
pub async fn refresh_news(s: S<'_>, source_id: Option<String>) -> AppResult<refresh::RefreshSummary> {
    service::refresh_news(&s, source_id).await
}

// ---------- CVE sources and articles ----------

#[tauri::command]
pub async fn sync_kev(s: S<'_>) -> AppResult<usize> {
    service::sync_kev(&s).await
}

/// Best available text for an article: the feed's full text when it supplied some, else the short summary.
#[derive(serde::Serialize)]
pub struct ArticleText {
    pub title: String,
    pub text: String,
    /// True when `text` is fuller than the headline excerpt (the feed itself supplied it).
    pub full: bool,
}

#[tauri::command]
pub fn article_text(s: S, id: i64) -> AppResult<ArticleText> {
    service::article_text(&s, id)
}

/// The newest News briefing (made in the background by local AI) and whether one is being gathered.
#[tauri::command]
pub fn news_briefing(s: S) -> AppResult<crate::ai::BriefingView> {
    service::news_briefing(&s)
}

/// Whether the Relevant to Me check is going through new articles right now.
#[tauri::command]
pub fn relevance_status(s: S) -> AppResult<crate::ai::RelevanceStatus> {
    service::relevance_status(&s)
}

#[tauri::command]
pub fn kev_status(s: S) -> AppResult<kev::KevStatus> {
    service::kev_status(&s)
}

/// Type-ahead for the CVE tool; reads only local data, so typing sends nothing anywhere.
#[tauri::command]
pub fn suggest_cves(s: S, query: String, limit: Option<usize>) -> AppResult<Vec<intel::suggest::CveSuggestion>> {
    service::suggest_cves(&s, query, limit)
}

// ---------- settings / AI / app ----------

#[tauri::command]
pub fn get_settings(s: S) -> AppResult<Settings> {
    service::get_settings(&s)
}

#[tauri::command]
pub async fn update_settings(s: S<'_>, changes: BTreeMap<String, String>) -> AppResult<Settings> {
    service::update_settings(&s, changes)
}

#[tauri::command]
pub async fn ollama_status(s: S<'_>) -> AppResult<OllamaStatus> {
    service::ollama_status(&s).await
}

/// Download one of the recommended models through the local Ollama (progress arrives as `model-pull` events).
#[tauri::command]
pub async fn ollama_pull(s: S<'_>, model: String) -> AppResult<()> {
    service::pull_model(&s, model)
}

// ---------- local web interface (desktop window only; the browser can never call these) ----------

type W<'a> = State<'a, Arc<crate::web::manager::WebHandle>>;

fn web_port_setting(s: &Shared) -> u16 {
    s.db().ok().and_then(|db| settings::load(&db).ok()).map(|x| x.web_port).unwrap_or(crate::web::DEFAULT_PORT)
}

#[tauri::command]
pub fn web_status(s: S, w: W) -> crate::web::manager::WebStatus {
    w.status(&s, web_port_setting(&s))
}

/// Turn the web interface on or off (and optionally change its port). The choice is saved and applied at once.
#[tauri::command]
pub async fn web_set(app: AppHandle, s: S<'_>, w: W<'_>, enabled: bool, port: Option<u16>) -> AppResult<crate::web::manager::WebStatus> {
    let shared = s.inner().clone();
    let port = port.unwrap_or_else(|| web_port_setting(&shared));
    if port < crate::web::manager::MIN_PORT {
        return invalid("The port must be a number from 1024 to 65535");
    }
    if enabled {
        w.start(&app, &shared, port).await.map_err(crate::error::AppError::Other)?;
    } else {
        w.stop();
    }
    let mut changes = BTreeMap::new();
    changes.insert(settings::WEB_ENABLED.to_string(), enabled.to_string());
    changes.insert(settings::WEB_PORT.to_string(), port.to_string());
    settings::update(&*shared.db()?, &changes)?;
    Ok(w.status(&shared, port))
}

/// Allow private-network host names (for example a Tailscale name) and restart the server if it is running so the change applies at once.
#[tauri::command]
pub async fn web_set_hosts(app: AppHandle, s: S<'_>, w: W<'_>, hosts: String) -> AppResult<crate::web::manager::WebStatus> {
    let shared = s.inner().clone();
    let list = crate::web::parse_hosts(&hosts).map_err(crate::error::AppError::Invalid)?;
    let mut changes = BTreeMap::new();
    changes.insert(settings::WEB_HOSTS.to_string(), list.join(","));
    settings::update(&*shared.db()?, &changes)?;
    let port = web_port_setting(&shared);
    if w.status(&shared, port).running {
        w.start(&app, &shared, port).await.map_err(crate::error::AppError::Other)?;
    }
    Ok(w.status(&shared, port))
}

/// Replace the secret: every old link and open browser tab stops working. Restarts the server if it is running.
#[tauri::command]
pub async fn web_new_token(app: AppHandle, s: S<'_>, w: W<'_>) -> AppResult<crate::web::manager::WebStatus> {
    let shared = s.inner().clone();
    crate::web::new_token(&shared);
    let port = web_port_setting(&shared);
    if w.status(&shared, port).running {
        w.start(&app, &shared, port).await.map_err(crate::error::AppError::Other)?;
    }
    Ok(w.status(&shared, port))
}

/// The QR code for a remote link, drawn on this computer so a phone can open the link with its camera.
#[tauri::command]
pub fn web_qr(link: String) -> AppResult<crate::web::QrMatrix> {
    crate::web::qr_matrix(&link).map_err(crate::error::AppError::Other)
}

/// Open a link in the user's default browser. Only called from an explicit click; only http(s).
#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> AppResult<()> {
    let u = store::require_http_url(&url)?;
    app.opener().open_url(u.as_str(), None::<&str>).map_err(|e| crate::error::AppError::Other(format!("could not open browser: {e}")))
}

/// Hide the window from the screen (cloak it) or show it again, without hiding it from the taskbar or taking its focus.
/// The full-screen switch cloaks the window while Windows changes its size: a resizing window can show things that
/// aren't the page (a grey stand-in, its frame, a half-drawn frame), and a cloaked window shows nothing at all
/// (src/ui/windowChrome.ts). The page is faded out at that moment anyway, so cloaking changes nothing else.
///
/// A window left cloaked would look as if Steelwire had vanished, so cloaking also arms a watchdog that shows the window
/// again after 2.5 s (the switch takes about one), unless something has cloaked or uncloaked it since.
#[tauri::command]
pub fn window_cloak(window: tauri::WebviewWindow, cloaked: bool) -> AppResult<()> {
    #[cfg(windows)]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static GENERATION: AtomicU64 = AtomicU64::new(0);
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        set_cloak(&window, cloaked)?;
        if cloaked {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(2500));
                if GENERATION.load(Ordering::SeqCst) == generation {
                    let _ = set_cloak(&window, false);
                }
            });
        }
    }
    #[cfg(not(windows))]
    let _ = (window, cloaked);
    Ok(())
}

#[cfg(windows)]
fn set_cloak(window: &tauri::WebviewWindow, cloaked: bool) -> AppResult<()> {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let hwnd = window.hwnd().map_err(|e| crate::error::AppError::Other(format!("no window handle: {e}")))?;
    let value: i32 = i32::from(cloaked);
    // SAFETY: a valid window handle from Tauri, and a pointer to a live 4-byte BOOL with its exact size, as the
    // attribute requires
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, std::ptr::from_ref(&value).cast(), std::mem::size_of::<i32>() as u32) }
        .map_err(|e| crate::error::AppError::Other(format!("could not hide or show the window: {e}")))
}

#[derive(Serialize)]
/// The few shared figures the window shows (reloaded after every change, so kept to what is actually displayed).
pub struct DashboardStats {
    /// CVEs you have looked up.
    pub cves: i64,
    /// Unread headlines from feeds that are on (the News tab's badge).
    pub unread_articles: i64,
    pub last_news_refresh: Option<String>,
    pub db_path: Option<String>,
}

#[tauri::command]
pub fn dashboard_stats(s: S) -> AppResult<DashboardStats> {
    service::dashboard_stats(&s)
}

// ---------- API keys ----------

/// Store an API key in the OS credential store. The key is write-only: it can never be read back by the UI.
#[tauri::command]
pub fn set_api_key(s: S, service: String, key: String) -> AppResult<()> {
    service::set_api_key(&s, service, key)
}

#[tauri::command]
pub fn clear_api_key(s: S, service: String) -> AppResult<()> {
    service::clear_api_key(&s, service)
}

#[derive(Serialize)]
pub struct ApiKeyStatus {
    pub nvd: bool,
}

#[tauri::command]
pub fn api_key_status(s: S) -> ApiKeyStatus {
    service::api_key_status(&s)
}
