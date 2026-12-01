use super::*;
use crate::db::open_memory;
use axum::http::Request as HttpRequest;
use http_body_util::BodyExt;
use std::sync::atomic::{AtomicBool, Ordering};
use tower::ServiceExt;

const PORT: u16 = 47321;
const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn state(headless: bool, quit: Arc<dyn Fn() + Send + Sync>) -> Arc<WebState> {
    state_with_stop(headless, quit).0
}

fn state_with_stop(headless: bool, quit: Arc<dyn Fn() + Send + Sync>) -> (Arc<WebState>, watch::Sender<bool>) {
    state_full(headless, quit, vec![])
}

const REMOTE: &str = "my-pc.tailnet-1234.ts.net";

fn remote_app() -> Router {
    router(state_full(false, Arc::new(|| {}), vec![REMOTE.to_string()]).0)
}

fn state_full(headless: bool, quit: Arc<dyn Fn() + Send + Sync>, hosts: Vec<String>) -> (Arc<WebState>, watch::Sender<bool>) {
    let (stop_tx, stop_rx) = watch::channel(false);
    let shared = Arc::new(Shared::new(open_memory(), reqwest::Client::new()));
    crate::news::sources::seed(&shared.db().unwrap()).unwrap();
    let assets: AssetFn = Arc::new(|p| match p {
        "index.html" => Some(Asset { bytes: b"<html>app</html>".to_vec(), mime: "text/html".into() }),
        "assets/app.js" => Some(Asset { bytes: b"console.log(1)".to_vec(), mime: "text/javascript".into() }),
        "apple-touch-icon.png" => Some(Asset { bytes: b"png".to_vec(), mime: "image/png".into() }),
        _ => None,
    });
    (Arc::new(WebState { shared, token: TOKEN.into(), port: PORT, headless, assets, hosts, quit, stop: stop_rx }), stop_tx)
}

fn app() -> Router {
    router(state(false, Arc::new(|| {})))
}

fn req(method: &str, uri: &str) -> axum::http::request::Builder {
    HttpRequest::builder().method(method).uri(uri).header("host", format!("127.0.0.1:{PORT}"))
}

fn with_cookie(b: axum::http::request::Builder) -> axum::http::request::Builder {
    b.header("cookie", format!("{COOKIE}={TOKEN}"))
}

async fn run(r: Router, rq: HttpRequest<Body>) -> (StatusCode, HeaderMap, String) {
    let res = r.oneshot(rq).await.unwrap();
    let (parts, body) = res.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    (parts.status, parts.headers, String::from_utf8_lossy(&bytes).to_string())
}

fn post_json(cmd: &str, body: &str) -> HttpRequest<Body> {
    with_cookie(req("POST", &format!("/api/invoke/{cmd}"))).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()
}

#[tokio::test]
async fn only_the_loopback_host_is_answered() {
    for bad in ["evil.example.com", "127.0.0.1:9999", "192.168.1.5:47321", ""] {
        let rq = HttpRequest::builder().uri("/api/info").header("host", bad).header("cookie", format!("{COOKIE}={TOKEN}")).body(Body::empty()).unwrap();
        assert_eq!(run(app(), rq).await.0, StatusCode::FORBIDDEN, "host {bad:?}");
    }
    for good in [format!("127.0.0.1:{PORT}"), format!("localhost:{PORT}"), format!("LOCALHOST:{PORT}")] {
        let rq =
            HttpRequest::builder().uri("/api/info").header("host", good.clone()).header("cookie", format!("{COOKIE}={TOKEN}")).body(Body::empty()).unwrap();
        assert_eq!(run(app(), rq).await.0, StatusCode::OK, "host {good}");
    }
}

#[tokio::test]
async fn nothing_works_without_the_token() {
    for uri in ["/", "/api/info", "/assets/app.js", "/some/page"] {
        assert_eq!(run(app(), req("GET", uri).body(Body::empty()).unwrap()).await.0, StatusCode::UNAUTHORIZED, "{uri}");
    }
    let wrong = req("GET", "/api/info").header("cookie", format!("{COOKIE}={}", "f".repeat(64))).body(Body::empty()).unwrap();
    assert_eq!(run(app(), wrong).await.0, StatusCode::UNAUTHORIZED);
    let short = req("GET", "/api/info").header("cookie", format!("{COOKIE}=abc")).body(Body::empty()).unwrap();
    assert_eq!(run(app(), short).await.0, StatusCode::UNAUTHORIZED);
    let (code, _, _) = run(app(), post_json("get_settings", "{}")).await;
    assert_eq!(code, StatusCode::OK, "sanity: the same call with the cookie is fine");
    let anon = req("POST", "/api/invoke/get_settings").header("content-type", "application/json").body(Body::from("{}")).unwrap();
    assert_eq!(run(app(), anon).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_link_token_becomes_a_strict_http_only_cookie() {
    let (code, h, page) = run(app(), req("GET", &format!("/?k={TOKEN}")).body(Body::empty()).unwrap()).await;
    // a page that moves on by itself (not a redirect), so the next request is same-site and carries the Strict cookie
    assert_eq!(code, StatusCode::OK);
    assert!(h.get("location").is_none());
    assert!(page.contains(r#"http-equiv="refresh" content="0;url=/""#), "{page}");
    assert!(!page.contains("<script") && !page.contains(TOKEN), "{page}");
    assert_eq!(h.get("cache-control").unwrap(), "no-store");
    assert_eq!(h.get("referrer-policy").unwrap(), "no-referrer");
    assert!(h.get("content-security-policy").unwrap().to_str().unwrap().starts_with("default-src 'none'"));
    let c = h.get("set-cookie").unwrap().to_str().unwrap();
    assert!(c.starts_with(&format!("{COOKIE}={TOKEN}")) && c.contains("HttpOnly") && c.contains("SameSite=Strict") && c.contains("Path=/"), "{c}");
    let (code, h, text) = run(app(), req("GET", &format!("/?k={}", "e".repeat(64))).body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED, "a wrong token is not exchanged for a cookie");
    assert!(h.get("set-cookie").is_none());
    assert!(text.contains("out of date"), "an old link is told apart from a missing cookie: {text}");
    // a cookie under any other name doesn't count
    let other = req("GET", "/api/info").header("cookie", format!("session={TOKEN}")).body(Body::empty()).unwrap();
    assert_eq!(run(app(), other).await.0, StatusCode::UNAUTHORIZED);
    // the header form (used by scripts) also works
    let rq = req("GET", "/api/info").header("x-steelwire-token", TOKEN).body(Body::empty()).unwrap();
    assert_eq!(run(app(), rq).await.0, StatusCode::OK);
}

#[tokio::test]
async fn cross_site_requests_are_refused() {
    let evil_origin = with_cookie(req("POST", "/api/invoke/get_settings"))
        .header("origin", "https://evil.example.com")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(run(app(), evil_origin).await.0, StatusCode::FORBIDDEN);
    let cross_site = with_cookie(req("POST", "/api/invoke/get_settings")).header("sec-fetch-site", "cross-site").body(Body::from("{}")).unwrap();
    assert_eq!(run(app(), cross_site).await.0, StatusCode::FORBIDDEN);
    let own = with_cookie(req("POST", "/api/invoke/get_settings"))
        .header("origin", format!("http://127.0.0.1:{PORT}"))
        .header("sec-fetch-site", "same-origin")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(run(app(), own).await.0, StatusCode::OK);
}

#[tokio::test]
async fn responses_carry_a_strict_policy_and_are_never_cached() {
    let (_, h, _) = run(app(), with_cookie(req("GET", "/api/info")).body(Body::empty()).unwrap()).await;
    let csp = h.get("content-security-policy").unwrap().to_str().unwrap();
    assert!(csp.contains("default-src 'self'") && csp.contains("script-src 'self'") && csp.contains("frame-ancestors 'none'") && !csp.contains("unsafe-eval"));
    assert_eq!(h.get("cache-control").unwrap(), "no-store");
    assert_eq!(h.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(h.get("referrer-policy").unwrap(), "no-referrer");
}

#[tokio::test]
async fn invoke_runs_allow_listed_commands_and_nothing_else() {
    let (code, _, body) = run(app(), post_json("list_articles", r#"{"filter":{"limit":5}}"#)).await;
    assert_eq!(code, StatusCode::OK);
    let v: Value = serde_json::from_str(&body).unwrap();
    assert!(v["ok"]["articles"].is_array() && v["ok"]["total"].is_number(), "{v}");

    // arguments use the same camelCase names the desktop interface sends
    let (_, _, body) = run(app(), post_json("add_cve", r#"{"raw":"cve-2024-3094"}"#)).await;
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["ok"]["value"], "CVE-2024-3094");

    // real failures come back as the same readable error string, not a crash
    let (code, _, body) = run(app(), post_json("add_cve", r#"{"raw":"example.com"}"#)).await;
    assert_eq!(code, StatusCode::OK);
    assert!(serde_json::from_str::<Value>(&body).unwrap()["err"].as_str().unwrap().len() > 3);
    let (_, _, body) = run(app(), post_json("get_cve", r#"{}"#)).await;
    assert!(serde_json::from_str::<Value>(&body).unwrap()["err"].as_str().unwrap().contains("`id`"), "missing arguments are named");

    // not on the list: other commands that exist in the desktop app, and nonsense
    for cmd in [
        "open_external",
        "delete_investigation",
        "export_investigation",
        "import_stix",
        "web_set",
        "web_status",
        "nope",
        "../etc/passwd",
        "set_analyst_verdict",
        "add_note",
        "delete_note",
        "add_tag",
        "remove_tag",
        "add_observation",
        "delete_observation",
        "add_relationship",
        "delete_relationship",
        "parse_indicator",
        "add_indicator",
        "lookup_entity",
        "list_entities",
    ] {
        let (code, _, _) = run(app(), post_json(cmd, "{}")).await;
        assert!(code == StatusCode::NOT_FOUND || code == StatusCode::METHOD_NOT_ALLOWED, "{cmd} must not be callable from the browser (got {code})");
    }
    let (code, _, _) = run(app(), with_cookie(req("POST", "/api/invoke/get_settings")).body(Body::from("{not json")).unwrap()).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn keys_are_write_only_over_the_web_too() {
    let st = state(false, Arc::new(|| {}));
    let r = router(st.clone());
    let (_, _, body) = run(r.clone(), post_json("set_api_key", r#"{"service":"nvd","key":"abcdefgh12345678"}"#)).await;
    assert!(serde_json::from_str::<Value>(&body).unwrap().get("ok").is_some());
    let (_, _, body) = run(r.clone(), post_json("api_key_status", "{}")).await;
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["ok"], json!({ "nvd": true }));
    assert!(!body.contains("abcdefgh12345678"), "the key must never appear in any response");
    let (_, _, body) = run(r, post_json("get_settings", "{}")).await;
    assert!(!body.contains("abcdefgh12345678"));
}

#[tokio::test]
async fn the_page_and_its_assets_are_served_and_unknown_routes_fall_back_to_the_app() {
    let (code, h, body) = run(app(), with_cookie(req("GET", "/")).body(Body::empty()).unwrap()).await;
    assert_eq!((code, body.as_str()), (StatusCode::OK, "<html>app</html>"));
    assert_eq!(h.get("content-type").unwrap(), "text/html");
    let (_, h, body) = run(app(), with_cookie(req("GET", "/assets/app.js")).body(Body::empty()).unwrap()).await;
    assert_eq!((body.as_str(), h.get("content-type").unwrap().to_str().unwrap()), ("console.log(1)", "text/javascript"));
    let (code, _, body) = run(app(), with_cookie(req("GET", "/news/anything")).body(Body::empty()).unwrap()).await;
    assert_eq!((code, body.as_str()), (StatusCode::OK, "<html>app</html>"), "single-page-app routes fall back to index.html");
    assert_eq!(run(app(), with_cookie(req("GET", "/missing.png")).body(Body::empty()).unwrap()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        run(app(), with_cookie(req("PUT", "/index.html")).header("content-type", "application/json").body(Body::empty()).unwrap()).await.0,
        StatusCode::METHOD_NOT_ALLOWED
    );
}

#[tokio::test]
async fn events_stream_is_server_sent_events() {
    let (code, h, _) = {
        let res = app().oneshot(with_cookie(req("GET", "/api/events")).body(Body::empty()).unwrap()).await.unwrap();
        (res.status(), res.headers().clone(), ())
    };
    assert_eq!(code, StatusCode::OK);
    assert!(h.get("content-type").unwrap().to_str().unwrap().starts_with("text/event-stream"));
}

#[tokio::test]
async fn quit_only_works_when_the_browser_is_the_only_interface() {
    let quit_called = Arc::new(AtomicBool::new(false));
    let q = quit_called.clone();
    let desktop = router(state(false, Arc::new(move || q.store(true, Ordering::SeqCst))));
    let (code, _, _) = run(desktop, with_cookie(req("POST", "/api/quit")).header("content-type", "application/json").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    assert!(!quit_called.load(Ordering::SeqCst), "the web page must not be able to close the desktop app");

    let q = quit_called.clone();
    let headless = router(state(true, Arc::new(move || q.store(true, Ordering::SeqCst))));
    let (code, _, _) = run(headless, with_cookie(req("POST", "/api/quit")).header("content-type", "application/json").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    assert!(quit_called.load(Ordering::SeqCst));
}

#[test]
fn token_is_created_once_persists_and_can_be_replaced() {
    let shared = Shared::new(open_memory(), reqwest::Client::new());
    let a = token(&shared);
    assert_eq!(a.len(), 64);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(token(&shared), a, "the same token every time, so a bookmarked link keeps working");
    let b = new_token(&shared);
    assert_ne!(a, b);
    assert_eq!(token(&shared), b);
}

#[test]
fn constant_time_compare_is_correct() {
    assert!(same("abc", "abc"));
    assert!(!same("abc", "abd"));
    assert!(!same("abc", "abcd"));
    assert!(!same("", "a"));
    assert!(same("", ""));
}

#[test]
fn the_web_allow_list_and_the_desktop_commands_stay_in_step() {
    // drift guard in both directions: every desktop command is either callable from the browser or explicitly
    // desktop-only, and nothing is allow-listed that the desktop app does not register
    let lib = include_str!("../lib.rs");
    let start = lib.find("generate_handler![").expect("handler list");
    let end = start + lib[start..].find(']').expect("end of handler list");
    let desktop: Vec<&str> = lib[start..end].split("commands::").skip(1).map(|s| s.trim_end_matches(|c: char| c == ',' || c.is_whitespace())).collect();
    assert!(desktop.len() > 30, "parsed {} commands", desktop.len());
    for c in dispatch::COMMANDS {
        assert!(desktop.contains(c), "{c} is in the web allow-list but not registered as a desktop command");
    }
    for c in &desktop {
        assert!(dispatch::COMMANDS.contains(c) ^ dispatch::DESKTOP_ONLY.contains(c), "{c} must be either allow-listed or desktop-only, not both or neither");
    }
    for c in dispatch::DESKTOP_ONLY {
        assert!(!dispatch::COMMANDS.contains(c));
    }
}

#[tokio::test]
async fn a_busy_port_is_reported_in_plain_words() {
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = l.local_addr().unwrap().port();
    let err = bind(port).await.unwrap_err();
    assert!(err.contains("already in use") && err.contains(&port.to_string()), "{err}");
}

#[test]
fn an_environment_token_must_be_long_and_plain() {
    // env_token reads the process environment, so exercise its validation rule directly on the same predicate
    let ok = |t: &str| t.len() >= 32 && t.len() <= 128 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    assert!(ok(&"a".repeat(32)) && ok("Test-Token_0123456789abcdef0123456789"));
    assert!(!ok("short") && !ok(&"a".repeat(129)) && !ok(&format!("{} space", "a".repeat(32))) && !ok(&format!("{};x", "a".repeat(32))));
}

#[tokio::test]
async fn switching_off_cuts_requests_and_live_event_streams() {
    let (st, stop) = state_with_stop(false, Arc::new(|| {}));
    let r = router(st.clone());
    assert_eq!(run(r.clone(), with_cookie(req("GET", "/api/info")).body(Body::empty()).unwrap()).await.0, StatusCode::OK);

    // an event stream that is open when the interface is switched off ends instead of lingering
    let res = r.clone().oneshot(with_cookie(req("GET", "/api/events")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let mut body = res.into_body();
    stop.send(true).unwrap();
    let ended = tokio::time::timeout(std::time::Duration::from_secs(2), async { while body.frame().await.is_some() {} }).await;
    assert!(ended.is_ok(), "the event stream must end once the server is stopped");

    // and an already-open connection (keep-alive) gets refused from then on, even with a valid cookie
    let (code, h, _) = run(r, with_cookie(req("GET", "/api/info")).body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(h.get("connection").unwrap(), "close");
}

fn remote(host: &str, uri: &str) -> axum::http::request::Builder {
    HttpRequest::builder().uri(uri).header("host", host).header("cookie", format!("{COOKIE}={TOKEN}"))
}

#[tokio::test]
async fn an_allowed_private_network_name_is_answered_and_look_alikes_are_not() {
    for ok in [REMOTE.to_string(), format!("{REMOTE}:443"), format!("{REMOTE}:{PORT}"), REMOTE.to_ascii_uppercase()] {
        let (code, _, _) = run(remote_app(), remote(&ok, "/api/info").body(Body::empty()).unwrap()).await;
        assert_eq!(code, StatusCode::OK, "host {ok}");
    }
    for bad in [
        format!("{REMOTE}.evil.com"),
        format!("evil-{REMOTE}"),
        format!("x.{REMOTE}"),
        format!("{REMOTE}:9999"),
        "other.tailnet-1234.ts.net".to_string(),
        "100.64.0.5".to_string(),
        "evil.com".to_string(),
    ] {
        let (code, _, _) = run(remote_app(), remote(&bad, "/api/info").body(Body::empty()).unwrap()).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "host {bad}");
    }
    // nothing is allowed until the user lists it
    let (code, _, _) = run(app(), remote(REMOTE, "/api/info").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // and the loopback rules are unchanged
    assert_eq!(run(remote_app(), req("GET", "/api/info").header("cookie", format!("{COOKIE}={TOKEN}")).body(Body::empty()).unwrap()).await.0, StatusCode::OK);
}

#[tokio::test]
async fn remote_requests_still_need_the_token_and_a_same_origin_page() {
    let (code, _, _) = run(remote_app(), HttpRequest::builder().uri("/api/info").header("host", REMOTE).body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED, "being on the allowed network is not enough without the secret");
    let own = remote(REMOTE, "/api/invoke/get_settings")
        .method("POST")
        .header("origin", format!("https://{REMOTE}"))
        .header("sec-fetch-site", "same-origin")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(run(remote_app(), own).await.0, StatusCode::OK);
    for evil in ["https://evil.com".to_string(), format!("https://{REMOTE}.evil.com"), "null".to_string(), format!("ftp://{REMOTE}")] {
        let rq = remote(REMOTE, "/api/invoke/get_settings").method("POST").header("origin", evil.clone()).body(Body::from("{}")).unwrap();
        assert_eq!(run(remote_app(), rq).await.0, StatusCode::FORBIDDEN, "origin {evil}");
    }
}

#[tokio::test]
async fn the_cookie_is_secure_whenever_the_page_is_reached_over_https() {
    let boot = |host: &str, extra: Option<(&str, &str)>| {
        let mut b = HttpRequest::builder().uri(format!("/?k={TOKEN}")).header("host", host.to_string());
        if let Some((k, v)) = extra {
            b = b.header(k, v);
        }
        b.body(Body::empty()).unwrap()
    };
    let (_, h, _) = run(remote_app(), boot(REMOTE, None)).await;
    let c = h.get("set-cookie").unwrap().to_str().unwrap().to_string();
    assert!(c.contains("; Secure") && c.contains("HttpOnly") && c.contains("SameSite=Strict"), "{c}");
    let (_, h, _) = run(app(), boot(&format!("127.0.0.1:{PORT}"), None)).await;
    assert!(!h.get("set-cookie").unwrap().to_str().unwrap().contains("Secure"), "plain loopback http keeps a normal cookie so it still works");
    let (_, h, _) = run(app(), boot(&format!("127.0.0.1:{PORT}"), Some(("x-forwarded-proto", "https")))).await;
    assert!(h.get("set-cookie").unwrap().to_str().unwrap().contains("; Secure"));
}

#[test]
fn host_names_are_validated_strictly() {
    assert_eq!(
        parse_hosts(
            "My-PC.tailnet-1234.ts.net, other.example.org
MY-PC.tailnet-1234.ts.net"
        )
        .unwrap(),
        vec!["my-pc.tailnet-1234.ts.net", "other.example.org"]
    );
    assert!(parse_hosts("").unwrap().is_empty());
    for bad in [
        "https://x.ts.net",
        "x.ts.net:443",
        "x.ts.net/path",
        "*.ts.net",
        "nodots",
        "100.64.0.5",
        "::1",
        "localhost",
        "a.localhost",
        "127.0.0.1",
        "-bad.example.com",
        "bad-.example.com",
        "under_score.example.com",
        "x..ts.net",
        "ex ample.com extra!",
    ] {
        assert!(parse_hosts(bad).is_err(), "{bad:?} must be refused");
    }
    assert!(parse_hosts("a.example.com b.example.com c.example.com d.example.com e.example.com f.example.com").is_err(), "at most 5");
}

#[test]
fn authority_parsing_handles_ports_and_ipv6() {
    assert_eq!(split_host("Example.com:8080"), ("example.com".to_string(), Some(8080)));
    assert_eq!(split_host("example.com"), ("example.com".to_string(), None));
    assert_eq!(split_host("[::1]:47321"), ("[::1]".to_string(), Some(47321)));
    assert_eq!(split_host("127.0.0.1:"), ("127.0.0.1:".to_string(), None));
}

fn remote_post(cmd: &str, body: &str) -> HttpRequest<Body> {
    remote(REMOTE, &format!("/api/invoke/{cmd}"))
        .method("POST")
        .header("origin", format!("https://{REMOTE}"))
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn a_remote_session_is_read_only() {
    // the page is told, so it can disable what it cannot do
    let (_, _, local) = run(remote_app(), with_cookie(req("GET", "/api/info")).body(Body::empty()).unwrap()).await;
    assert!(local.contains("\"read_only\":false"), "{local}");
    let (_, _, far) = run(remote_app(), remote(REMOTE, "/api/info").body(Body::empty()).unwrap()).await;
    assert!(far.contains("\"read_only\":true"), "{far}");

    // reading works remotely
    for (cmd, body) in [("get_settings", "{}"), ("news_categories", "{}"), ("kev_status", "{}"), ("api_key_status", "{}")] {
        let (code, _, text) = run(remote_app(), remote_post(cmd, body)).await;
        assert_eq!(code, StatusCode::OK, "{cmd}: {text}");
        assert!(text.contains("\"ok\""), "{cmd}: {text}");
    }
    // changing anything is refused before the command runs, with a plain explanation
    for cmd in [
        "update_settings",
        "set_api_key",
        "clear_api_key",
        "delete_cve",
        "clear_lookup_history",
        "add_news_source",
        "remove_news_source",
        "set_news_source_enabled",
        "set_bookmark",
        "mark_all_read",
        "delete_ai_output",
    ] {
        let (code, _, text) = run(remote_app(), remote_post(cmd, "{}")).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{cmd}");
        assert!(text.contains("read-only remote session"), "{cmd}: {text}");
    }
    // the same commands still run for a browser on this computer
    let (code, _, text) = run(remote_app(), post_json("clear_lookup_history", "{}")).await;
    assert_eq!(code, StatusCode::OK, "{text}");
    // and a remote session cannot quit a headless Steelwire
    let quit_called = Arc::new(AtomicBool::new(false));
    let q = quit_called.clone();
    let headless = router(state_full(true, Arc::new(move || q.store(true, Ordering::SeqCst)), vec![REMOTE.to_string()]).0);
    let rq = remote(REMOTE, "/api/quit")
        .method("POST")
        .header("origin", format!("https://{REMOTE}"))
        .header("sec-fetch-site", "same-origin")
        .body(Body::empty())
        .unwrap();
    assert_eq!(run(headless, rq).await.0, StatusCode::FORBIDDEN);
    assert!(!quit_called.load(Ordering::SeqCst));
}

#[test]
fn the_remote_allow_list_is_a_strict_subset_with_nothing_destructive() {
    for c in dispatch::REMOTE_COMMANDS {
        assert!(dispatch::COMMANDS.contains(c), "{c} is remote-allowed but not web-allowed");
    }
    for c in dispatch::REMOTE_COMMANDS {
        for word in ["delete", "clear", "remove", "update", "set_", "add_news", "mark_all"] {
            assert!(!c.contains(word), "{c} looks like it changes something; remote sessions are read-only");
        }
    }
}

#[tokio::test]
async fn the_fully_qualified_form_with_a_trailing_dot_is_the_same_host() {
    assert_eq!(parse_hosts("My-PC.tailnet-1234.ts.net.").unwrap(), vec!["my-pc.tailnet-1234.ts.net"]);
    assert!(parse_hosts("x.ts.net..").is_err());
    let (code, _, _) = run(remote_app(), remote(&format!("{REMOTE}."), "/api/info").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::OK);
    let (code, _, _) = run(remote_app(), remote(&format!("{REMOTE}.evil.com."), "/api/info").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_refused_host_is_named_so_it_can_be_compared_with_settings() {
    let (code, _, text) = run(app(), remote("other-pc.tailnet-9.ts.net", "/api/info").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    assert!(text.contains("“other-pc.tailnet-9.ts.net”"), "{text}");
    // anything that is not a plain host name is not echoed
    let (_, _, text) = run(app(), remote("evil<script>.com", "/api/info").body(Body::empty()).unwrap()).await;
    assert!(!text.contains('<'), "{text}");
    assert!(text.starts_with("Steelwire only answers"), "{text}");
}

#[tokio::test]
async fn only_the_brand_icons_are_served_without_the_secret() {
    // a phone fetches the Home Screen icon without the session cookie
    let (code, h, _) = run(app(), req("GET", "/apple-touch-icon.png").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(h.get("content-type").unwrap(), "image/png");
    let (code, _, _) = run(app(), req("GET", "/apple-touch-icon.png?v=globe").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::OK, "the cache-busting query does not matter");
    // nothing else: not the page, not other assets, not the API, not a POST to the icon's path
    for path in ["/", "/assets/app.js", "/api/info", "/apple-touch-icon.png/../index.html"] {
        let (code, _, _) = run(app(), req("GET", path).body(Body::empty()).unwrap()).await;
        assert_ne!(code, StatusCode::OK, "{path} must need the secret");
    }
    let rq = req("POST", "/apple-touch-icon.png").header("origin", format!("http://127.0.0.1:{PORT}")).body(Body::empty()).unwrap();
    assert_ne!(run(app(), rq).await.0, StatusCode::OK);
    // and the host check still applies first
    let (code, _, _) = run(app(), HttpRequest::builder().uri("/apple-touch-icon.png").header("host", "evil.com").body(Body::empty()).unwrap()).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_proxied_request_claiming_to_be_local_is_still_read_only() {
    // through the private-network proxy a client picks its own Host header; the proxy's forwarding header gives it away
    for header in ["x-forwarded-for", "forwarded", "tailscale-user-login"] {
        let rq = with_cookie(req("POST", "/api/invoke/update_settings"))
            .header(header, "100.101.102.103")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"changes":{"news.auto_refresh":"false"}}"#))
            .unwrap();
        let (code, _, text) = run(remote_app(), rq).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{header}: {text}");
        assert!(text.contains("read-only remote session"), "{header}: {text}");
        let info = with_cookie(req("GET", "/api/info")).header(header, "x").body(Body::empty()).unwrap();
        assert!(run(remote_app(), info).await.2.contains("\"read_only\":true"), "{header}");
    }
    // a browser on this computer sends none of them and keeps full control
    let (code, _, text) = run(remote_app(), post_json("update_settings", r#"{"changes":{"news.auto_refresh":"false"}}"#)).await;
    assert_eq!(code, StatusCode::OK, "{text}");
}

#[test]
fn token_comparison_needs_the_exact_length_too() {
    let t = "a".repeat(64);
    assert!(!same(&t, &format!("{t}{}", "\0".repeat(256))), "a length difference never cancels out");
    assert!(same(&t, &t));
}

#[test]
fn remote_links_become_qr_codes_and_nothing_else_does() {
    let link = remote_url(REMOTE, TOKEN);
    let q = qr_matrix(&link).unwrap();
    assert_eq!(q.dark.len(), q.size * q.size);
    assert!(q.size >= 21 && (q.size - 17).is_multiple_of(4), "a QR code is 17 + 4n modules wide: {}", q.size);
    // the top-left finder pattern: a dark 7x7 ring around a light ring around a dark 3x3 centre
    assert!((0..7).all(|i| q.dark[i] && q.dark[6 * q.size + i]));
    assert!(!q.dark[q.size + 1] && q.dark[3 * q.size + 3]);
    assert!(qr_matrix("http://127.0.0.1:47321/?k=abc").is_err());
    assert!(qr_matrix(&format!("https://{}", "a".repeat(600))).is_err());
}
