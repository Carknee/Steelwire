//! The commands a browser on the local web interface may call, and how each one maps onto `service.rs`.
//! The allow-list is written out by hand on purpose: adding a desktop command never exposes it to the browser by
//! accident. Tests keep it in step with the desktop command list in both directions (see `web/tests.rs`).

use crate::error::AppError;
use crate::news::store;
use crate::service;
use crate::state::Shared;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Desktop commands a browser can never call: opening links (the page does that itself) and anything that manages
/// the web server that is serving the page, or the desktop window itself. Listed so a test can check every command is placed on one side or the other.
#[cfg(test)]
pub const DESKTOP_ONLY: &[&str] = &["open_external", "web_status", "web_set", "web_set_hosts", "web_new_token", "window_cloak", "web_qr"];

pub const COMMANDS: &[&str] = &[
    "add_cve",
    "lookup_cve",
    "cve_history",
    "get_cve",
    "delete_cve",
    "clear_lookup_history",
    "search",
    "list_news_sources",
    "set_news_source_enabled",
    "add_news_source",
    "remove_news_source",
    "news_categories",
    "list_articles",
    "mark_articles_read",
    "mark_all_read",
    "set_bookmark",
    "news_history",
    "refresh_news",
    "sync_kev",
    "article_text",
    "news_briefing",
    "relevance_status",
    "kev_status",
    "suggest_cves",
    "get_settings",
    "update_settings",
    "ollama_status",
    "ollama_pull",
    "dashboard_stats",
    "set_api_key",
    "clear_api_key",
    "api_key_status",
];

/// The commands a remote session may call. Remote means the request came through a private-network proxy (a Tailscale
/// name), not from a browser on this computer. A remote session is read-only: it can read the news and look up CVEs,
/// but it cannot change settings, sources or keys, delete or clear anything, save or unsave articles, or mark
/// everything read. This is an allow-list on purpose: a command added later stays out of remote sessions until it is
/// listed here.
pub const REMOTE_COMMANDS: &[&str] = &[
    "add_cve",
    "lookup_cve",
    "cve_history",
    "get_cve",
    "search",
    "list_news_sources",
    "news_categories",
    "list_articles",
    "mark_articles_read",
    "news_history",
    "refresh_news",
    "sync_kev",
    "article_text",
    "news_briefing",
    "relevance_status",
    "kev_status",
    "suggest_cves",
    "get_settings",
    "ollama_status",
    "dashboard_stats",
    "api_key_status",
];

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| format!("Bad or missing argument `{key}`: {e}"))
}

fn out<T: serde::Serialize, E: std::fmt::Display>(r: Result<T, E>) -> Result<Value, String> {
    match r {
        Ok(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Run one allow-listed command. The error string is what the interface shows, exactly like a rejected Tauri call.
pub async fn call(shared: &Arc<Shared>, cmd: &str, args: Value) -> Result<Value, String> {
    match cmd {
        "add_cve" => {
            let raw: String = arg(&args, "raw")?;
            out(service::add_cve(shared, raw))
        }
        "lookup_cve" => {
            let entity_id: i64 = arg(&args, "entityId")?;
            out(service::lookup_cve(shared, entity_id).await)
        }
        "cve_history" => {
            let limit: Option<i64> = arg(&args, "limit")?;
            out(service::cve_history(shared, limit))
        }
        "get_cve" => {
            let id: i64 = arg(&args, "id")?;
            out(service::get_cve(shared, id))
        }
        "delete_cve" => {
            let entity_id: i64 = arg(&args, "entityId")?;
            out(service::delete_cve(shared, entity_id))
        }
        "clear_lookup_history" => out(service::clear_lookup_history(shared)),
        "search" => {
            let query: String = arg(&args, "query")?;
            out(service::search(shared, query))
        }
        "list_news_sources" => out(service::list_news_sources(shared)),
        "set_news_source_enabled" => {
            let id: String = arg(&args, "id")?;
            let enabled: bool = arg(&args, "enabled")?;
            out(service::set_news_source_enabled(shared, id, enabled))
        }
        "add_news_source" => {
            let link: String = arg(&args, "link")?;
            out(service::add_news_source(shared, link).await)
        }
        "remove_news_source" => {
            let id: String = arg(&args, "id")?;
            out(service::remove_news_source(shared, id))
        }
        "news_categories" => out(Ok::<_, AppError>(service::news_categories())),
        "list_articles" => {
            let filter: store::ArticleFilter = arg(&args, "filter")?;
            out(service::list_articles(shared, filter))
        }
        "mark_articles_read" => {
            let ids: Vec<i64> = arg(&args, "ids")?;
            let read: bool = arg(&args, "read")?;
            out(service::mark_articles_read(shared, ids, read))
        }
        "mark_all_read" => {
            let filter: store::ArticleFilter = arg(&args, "filter")?;
            out(service::mark_all_read(shared, filter))
        }
        "set_bookmark" => {
            let id: i64 = arg(&args, "id")?;
            let bookmarked: bool = arg(&args, "bookmarked")?;
            out(service::set_bookmark(shared, id, bookmarked))
        }
        "news_history" => {
            let source_id: Option<String> = arg(&args, "sourceId")?;
            let limit: Option<i64> = arg(&args, "limit")?;
            out(service::news_history(shared, source_id, limit))
        }
        "refresh_news" => {
            let source_id: Option<String> = arg(&args, "sourceId")?;
            out(service::refresh_news(shared, source_id).await)
        }
        "sync_kev" => out(service::sync_kev(shared).await),
        "article_text" => {
            let id: i64 = arg(&args, "id")?;
            out(service::article_text(shared, id))
        }
        "news_briefing" => out(service::news_briefing(shared)),
        "relevance_status" => out(service::relevance_status(shared)),
        "kev_status" => out(service::kev_status(shared)),
        "suggest_cves" => {
            let query: String = arg(&args, "query")?;
            let limit: Option<usize> = arg(&args, "limit")?;
            out(service::suggest_cves(shared, query, limit))
        }
        "get_settings" => out(service::get_settings(shared)),
        "update_settings" => {
            let changes: BTreeMap<String, String> = arg(&args, "changes")?;
            out(service::update_settings(shared, changes))
        }
        "ollama_status" => out(service::ollama_status(shared).await),
        "ollama_pull" => {
            let model: String = arg(&args, "model")?;
            out(service::pull_model(shared, model))
        }
        "dashboard_stats" => out(service::dashboard_stats(shared)),
        "set_api_key" => {
            let service: String = arg(&args, "service")?;
            let key: String = arg(&args, "key")?;
            out(service::set_api_key(shared, service, key))
        }
        "clear_api_key" => {
            let service: String = arg(&args, "service")?;
            out(service::clear_api_key(shared, service))
        }
        "api_key_status" => out(Ok::<_, AppError>(service::api_key_status(shared))),
        _ => Err(format!("Unknown command: {cmd}")),
    }
}
