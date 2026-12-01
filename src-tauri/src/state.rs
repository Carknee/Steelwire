use crate::error::{AppError, AppResult};
use crate::secrets::{MemoryStore, SecretStore};
use rusqlite::Connection;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use tokio::sync::broadcast;

/// A backend event for whoever is listening: the desktop window (forwarded to Tauri) and any browser connected to the
/// local web interface (server-sent events). One bus means both see exactly the same real progress.
#[derive(Debug, Clone)]
pub struct AppEvent {
    pub name: String,
    pub payload: Value,
}

/// Shared application state. Rust owns the database, the network and the API keys; the frontend only calls commands.
pub struct Shared {
    db: Mutex<Connection>,
    pub http: reqwest::Client,
    pub news_refreshing: AtomicBool,
    pub secrets: Box<dyn SecretStore>,
    /// Where the database file lives (shown in Settings). None for in-memory databases.
    pub db_path: Option<String>,
    events: broadcast::Sender<AppEvent>,
    /// A background local-AI run (relevance and the briefing) is in progress; only one runs at a time.
    pub ai_busy: AtomicBool,
    /// Set when a run was asked for while one was going (for example the Relevant to Me list changed): the running one
    /// goes round again when it finishes, so the request is never lost.
    pub ai_rerun: AtomicBool,
    /// The Relevant to Me check has articles to go through right now (News shows "Fetching New Articles").
    pub relevance_checking: AtomicBool,
    /// What the briefing is doing right now (gathering, or found nothing new), for the News card.
    pub briefing: Mutex<crate::ai::BriefingStatus>,
    /// A model download through Ollama is in progress (Settings › Local AI); only one runs at a time.
    pub model_pulling: AtomicBool,
}

impl Shared {
    /// Defaults to an in-memory secret store (tests); the app installs the OS store with `with_secrets`.
    pub fn new(conn: Connection, http: reqwest::Client) -> Self {
        let (events, _) = broadcast::channel(256);
        Self {
            db: Mutex::new(conn),
            http,
            news_refreshing: AtomicBool::new(false),
            secrets: Box::new(MemoryStore::default()),
            db_path: None,
            events,
            ai_busy: AtomicBool::new(false),
            ai_rerun: AtomicBool::new(false),
            relevance_checking: AtomicBool::new(false),
            briefing: Mutex::new(Default::default()),
            model_pulling: AtomicBool::new(false),
        }
    }

    pub fn with_secrets(mut self, s: Box<dyn SecretStore>) -> Self {
        self.secrets = s;
        self
    }

    pub fn with_db_path(mut self, p: String) -> Self {
        self.db_path = Some(p);
        self
    }

    /// Lock the database. Never hold the guard across an `.await`.
    pub fn db(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.db.lock().map_err(|_| AppError::Other("database lock poisoned".into()))
    }

    /// Publish an event. Having no listeners is normal and not an error.
    pub fn emit(&self, name: &str, payload: Value) {
        let _ = self.events.send(AppEvent { name: name.to_string(), payload });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AppEvent> {
        self.events.subscribe()
    }
}
