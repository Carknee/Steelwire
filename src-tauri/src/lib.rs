pub mod ai;
pub mod commands;
pub mod db;
pub mod entities;
pub mod error;
pub mod indicators;
pub mod intel;
pub mod net;
pub mod news;
pub mod ollama;
pub mod screen;
pub mod search;
pub mod secrets;
pub mod service;
pub mod settings;
pub mod state;
pub mod web;

use state::Shared;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

/// Background scheduler: checks once a minute whether a news refresh is due.
/// Requests are further staggered and bounded inside `news::refresh`.
fn spawn_news_scheduler(shared: Arc<Shared>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        // apply the retention setting once at start, even when automatic refresh is off
        if let Ok(db) = shared.db() {
            if let Ok(s) = settings::load(&db) {
                let _ = news::store::prune_old(&db, s.news_retention_days, chrono::Utc::now());
            }
        }
        // the briefing and relevance checks catch up on whatever arrived while Steelwire was closed
        tauri::async_runtime::spawn(ai::background(shared.clone()));
        loop {
            let due = shared.db().ok().and_then(|db| news::refresh::is_due(&db).ok()).unwrap_or(false);
            if due {
                let result = news::refresh::refresh(&shared, None, Some(commands::progress_emitter(&shared))).await;
                commands::progress_finished(&shared);
                if let Ok(summary) = result {
                    if !summary.already_running {
                        shared.emit("news-updated", serde_json::json!(summary.new_articles));
                        tauri::async_runtime::spawn(ai::background(shared.clone()));
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

/// Open the local web interface in the default browser.
fn open_in_browser(app: &tauri::AppHandle, url: &str) {
    use tauri_plugin_opener::OpenerExt;
    let _ = app.opener().open_url(url, None::<&str>);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let cli = web::manager::parse_cli(std::env::args());
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // Closing is driven by the page (a short fade, then it destroys the window). A minimized or hidden window's page
        // is suspended by WebView2 and would never finish, so close those at once; in any other case force the close
        // after a short grace period if the page hasn't done it.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                let hidden = window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(true);
                let w = window.clone();
                if hidden {
                    let _ = w.destroy();
                } else {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(2000)); // the page's closing sequence is about 1 s and caps itself at 1.5 s
                        let _ = w.destroy();
                    });
                }
            }
        })
        .setup(move |app| {
            // STEELWIRE_DATA_DIR points the app at another folder (testing against a copy of real data); normally unset.
            let test_dir = std::env::var_os("STEELWIRE_DATA_DIR").map(std::path::PathBuf::from);
            let dir = test_dir.map_or_else(|| app.path().app_data_dir(), Ok)?;
            std::fs::create_dir_all(&dir)?;
            let db_file = dir.join(db::FILE);
            let conn = db::open(&db_file)?;
            news::sources::seed(&conn)?;
            let shared = Shared::new(conn, net::build_client()?).with_db_path(db_file.display().to_string());
            #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
            let shared = shared.with_secrets(Box::new(secrets::OsStore));
            let shared = Arc::new(shared);
            app.manage(shared.clone());
            let web_handle = Arc::new(web::manager::WebHandle::new(cli.web));
            app.manage(web_handle.clone());

            // one event bus: the window and any browser on the local web interface see the same real progress
            {
                let mut rx = shared.subscribe();
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        match rx.recv().await {
                            Ok(e) => {
                                let _ = handle.emit(&e.name, e.payload);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(_) => break,
                        }
                    }
                });
            }
            spawn_news_scheduler(shared.clone());

            // the desktop window (skipped with --web, where the browser is the only interface)
            if !cli.web {
                let cfg = &app.config().app.windows[0];
                let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), cfg)?;
                // opens on the primary screen, sized to fit it (screen.rs)
                if let Ok(Some(m)) = app.primary_monitor() {
                    let (scale, work) = (m.scale_factor(), m.work_area().size);
                    let min = (cfg.min_width.unwrap_or(cfg.width), cfg.min_height.unwrap_or(cfg.height));
                    let fit = screen::fit((cfg.width, cfg.height), min, (f64::from(work.width) / scale, f64::from(work.height) / scale));
                    window = window.inner_size(fit.size.0, fit.size.1).min_inner_size(fit.min.0, fit.min.1);
                }
                window.build()?;
            }

            // the local web interface: on when the user turned it on in Settings, or always with --web
            let settings = shared.db().ok().and_then(|db| settings::load(&db).ok());
            let want_web = cli.web || settings.as_ref().map(|s| s.web_enabled).unwrap_or(false);
            if want_web {
                let port = cli.port.or(settings.as_ref().map(|s| s.web_port)).unwrap_or(web::DEFAULT_PORT);
                let (app_handle, shared2, headless) = (app.handle().clone(), shared.clone(), cli.web);
                tauri::async_runtime::spawn(async move {
                    match web_handle.start(&app_handle, &shared2, port).await {
                        Ok(()) => {
                            let url = web::url(port, &web::token(&shared2));
                            if headless {
                                println!("Steelwire web interface: {url}");
                                if !cli.no_browser {
                                    open_in_browser(&app_handle, &url);
                                }
                            }
                        }
                        Err(e) => {
                            eprintln!("{e}");
                            if headless {
                                // most likely another Steelwire is already serving on this port: just open it
                                if e.contains("already in use") && !cli.no_browser {
                                    open_in_browser(&app_handle, &web::url(port, &web::token(&shared2)));
                                }
                                app_handle.exit(1);
                            }
                        }
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::window_cloak,
            commands::add_cve,
            commands::lookup_cve,
            commands::cve_history,
            commands::get_cve,
            commands::delete_cve,
            commands::clear_lookup_history,
            commands::search,
            commands::list_news_sources,
            commands::set_news_source_enabled,
            commands::add_news_source,
            commands::remove_news_source,
            commands::news_categories,
            commands::list_articles,
            commands::mark_articles_read,
            commands::mark_all_read,
            commands::set_bookmark,
            commands::news_history,
            commands::refresh_news,
            commands::sync_kev,
            commands::kev_status,
            commands::suggest_cves,
            commands::web_status,
            commands::web_set,
            commands::web_new_token,
            commands::web_set_hosts,
            commands::web_qr,
            commands::article_text,
            commands::news_briefing,
            commands::relevance_status,
            commands::get_settings,
            commands::update_settings,
            commands::ollama_status,
            commands::ollama_pull,
            commands::open_external,
            commands::dashboard_stats,
            commands::set_api_key,
            commands::clear_api_key,
            commands::api_key_status,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Steelwire")
        .run(|app, event| {
            // Fold the write-ahead log into the main database file on exit so a copy of steelwire.db is always complete.
            if let tauri::RunEvent::Exit = event {
                if let Some(shared) = app.try_state::<Arc<Shared>>() {
                    if let Ok(db) = shared.db() {
                        let _ = db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
                    }
                }
            }
        });
}
