//! Starting, stopping and reporting on the local web server (the part that needs the Tauri app handle).

use super::{Asset, AssetFn, WebState};
use crate::state::Shared;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::AppHandle;
use tokio::sync::watch;

pub const MIN_PORT: u16 = 1024;

/// Command-line options. `--web` runs with no window (the browser is the only interface).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cli {
    pub web: bool,
    pub no_browser: bool,
    pub port: Option<u16>,
}

pub fn parse_cli<I: IntoIterator<Item = String>>(args: I) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--web" => cli.web = true,
            "--no-browser" => cli.no_browser = true,
            "--port" => cli.port = it.next().and_then(|p| p.parse::<u16>().ok()).filter(|p| *p >= MIN_PORT),
            _ => {
                if let Some(p) = a.strip_prefix("--port=") {
                    cli.port = p.parse::<u16>().ok().filter(|p| *p >= MIN_PORT);
                }
            }
        }
    }
    cli
}

#[derive(Debug, Serialize, Clone)]
pub struct WebStatus {
    pub running: bool,
    pub port: u16,
    /// The full link including the secret. Shown only inside the desktop app's own window.
    pub url: Option<String>,
    pub headless: bool,
    pub error: Option<String>,
    /// Private-network host names the server currently accepts, and the matching links (shown only in the desktop window).
    pub hosts: Vec<String>,
    pub remote_urls: Vec<String>,
}

struct Running {
    port: u16,
    stop: watch::Sender<bool>,
}

pub struct WebHandle {
    running: Mutex<Option<Running>>,
    last_error: Mutex<Option<String>>,
    pub headless: bool,
}

impl WebHandle {
    pub fn new(headless: bool) -> Self {
        Self { running: Mutex::new(None), last_error: Mutex::new(None), headless }
    }

    pub fn stop(&self) {
        if let Some(r) = self.running.lock().ok().and_then(|mut g| g.take()) {
            let _ = r.stop.send(true);
        }
    }

    pub fn status(&self, shared: &Shared, configured_port: u16) -> WebStatus {
        let running = self.running.lock().ok().and_then(|g| g.as_ref().map(|r| r.port));
        let error = self.last_error.lock().ok().and_then(|g| g.clone());
        let hosts = shared.db().ok().and_then(|db| crate::settings::load(&db).ok()).map(|s| s.web_allowed_hosts).unwrap_or_default();
        match running {
            Some(port) => {
                let t = super::token(shared);
                WebStatus {
                    running: true,
                    port,
                    url: Some(super::url(port, &t)),
                    headless: self.headless,
                    error,
                    remote_urls: hosts.iter().map(|h| super::remote_url(h, &t)).collect(),
                    hosts,
                }
            }
            None => WebStatus { running: false, port: configured_port, url: None, headless: self.headless, error, hosts, remote_urls: vec![] },
        }
    }

    /// Bind first (so a busy port is reported before anything starts), then serve in the background.
    pub async fn start(&self, app: &AppHandle, shared: &Arc<Shared>, port: u16) -> Result<(), String> {
        self.stop();
        let listener = match super::bind(port).await {
            Ok(l) => l,
            Err(e) => {
                if let Ok(mut g) = self.last_error.lock() {
                    *g = Some(e.clone());
                }
                return Err(e);
            }
        };
        let resolver = app.clone();
        let assets: AssetFn = Arc::new(move |p| resolver.asset_resolver().get(p.to_string()).map(|a| Asset { bytes: a.bytes.to_vec(), mime: a.mime_type }));
        let quitter = app.clone();
        let (stop_tx, stop_rx) = watch::channel(false);
        let state = Arc::new(WebState {
            shared: shared.clone(),
            token: super::token(shared),
            port,
            headless: self.headless,
            hosts: shared.db().ok().and_then(|db| crate::settings::load(&db).ok()).map(|s| s.web_allowed_hosts).unwrap_or_default(),
            assets,
            quit: Arc::new(move || quitter.exit(0)),
            stop: stop_rx,
        });
        tauri::async_runtime::spawn(super::serve(state, listener));
        if let Ok(mut g) = self.running.lock() {
            *g = Some(Running { port, stop: stop_tx });
        }
        if let Ok(mut g) = self.last_error.lock() {
            *g = None;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cli(args: &[&str]) -> Cli {
        parse_cli(std::iter::once("steelwire.exe").chain(args.iter().copied()).map(String::from))
    }

    #[test]
    fn parses_the_command_line() {
        assert_eq!(cli(&[]), Cli::default());
        assert_eq!(cli(&["--web"]), Cli { web: true, no_browser: false, port: None });
        assert_eq!(cli(&["--web", "--no-browser", "--port", "50000"]), Cli { web: true, no_browser: true, port: Some(50000) });
        assert_eq!(cli(&["--port=47400"]).port, Some(47400));
        assert_eq!(cli(&["--port", "80"]).port, None, "privileged ports are ignored");
        assert_eq!(cli(&["--port", "abc"]).port, None);
        assert!(cli(&["--unknown", "--web"]).web);
    }

    #[test]
    fn status_reports_not_running_with_the_configured_port() {
        let shared = Shared::new(crate::db::open_memory(), reqwest::Client::new());
        let h = WebHandle::new(false);
        let s = h.status(&shared, 47321);
        assert!(!s.running && s.port == 47321 && s.url.is_none() && s.error.is_none() && !s.headless);
    }
}
