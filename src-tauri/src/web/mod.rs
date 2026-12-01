//! Local web interface: the same app, served to a browser on this computer only.
//!
//! Safety model (a local server is reachable by every web page you visit, so it must defend itself):
//! - it listens on 127.0.0.1 only, never on a network address (remote use goes through a private-network proxy such as
//!   `tailscale serve`, which connects to loopback, with its host name explicitly allowed in Settings);
//! - every request must name the loopback host, which defeats DNS-rebinding;
//! - state-changing requests must come from this server's own origin (Origin / Sec-Fetch-Site checks);
//! - everything except the two brand icons needs a secret token: the link you open carries it once, the server answers with a
//!   HttpOnly, SameSite=Strict cookie, and the token itself is kept in the OS credential store;
//! - only the commands in `dispatch::COMMANDS` can be called, and none of them can read an API key back,
//!   open links, or manage this server;
//! - a remote session (one that arrives through an allowed private-network name rather than loopback) is read-only:
//!   it may call only `dispatch::REMOTE_COMMANDS`, and cannot quit a headless Steelwire;
//! - responses carry a strict Content-Security-Policy and are never cached.

pub mod dispatch;
pub mod manager;

use crate::state::Shared;
use axum::body::{Body, Bytes};
use axum::extract::{Path, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::watch;
use tokio_stream::wrappers::BroadcastStream;

pub const COOKIE: &str = "steelwire_session";
pub const DEFAULT_PORT: u16 = 47321;
const TOKEN_SECRET: &str = "web_token";
/// Every command takes a small JSON body (the largest is a list of article ids to mark read): anything bigger is refused
/// before it is read into memory.
const MAX_BODY: usize = 1024 * 1024;

pub struct Asset {
    pub bytes: Vec<u8>,
    pub mime: String,
}
pub type AssetFn = Arc<dyn Fn(&str) -> Option<Asset> + Send + Sync>;

pub struct WebState {
    pub shared: Arc<Shared>,
    pub token: String,
    pub port: u16,
    /// True when Steelwire was started with --web and has no window of its own (the browser is the only interface).
    pub headless: bool,
    pub assets: AssetFn,
    /// Extra hostnames the user allowed for private-network access (for example a Tailscale name). The server still only
    /// listens on 127.0.0.1; a private-network proxy forwards to it, and these are the Host names that proxy will use.
    pub hosts: Vec<String>,
    pub quit: Arc<dyn Fn() + Send + Sync>,
    /// Flips to true when the server is switched off: new requests get a 503 and live event streams end, so an open
    /// browser tab cannot keep using an already-open connection after the user turned the interface off.
    pub stop: watch::Receiver<bool>,
}

// ---------- token ----------

fn random_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// A token supplied through the environment (for scripts and automated tests that need a fixed secret instead of the
/// saved one). Never saved anywhere. Must be 32-128 characters of letters, digits, `-` or `_`.
fn env_token() -> Option<String> {
    let t = std::env::var("STEELWIRE_WEB_TOKEN").ok()?;
    (t.len() >= 32 && t.len() <= 128 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(t)
}

/// The saved token, creating one the first time. Kept in the OS credential store, so the same bookmark keeps working.
pub fn token(shared: &Shared) -> String {
    if let Some(t) = env_token() {
        return t;
    }
    if let Some(t) = shared.secrets.get(TOKEN_SECRET).filter(|t| t.len() >= 32) {
        return t;
    }
    new_token(shared)
}

/// Replace the token: every old link and open browser session stops working.
pub fn new_token(shared: &Shared) -> String {
    let t = random_token();
    let _ = shared.secrets.set(TOKEN_SECRET, &t);
    t
}

/// Length-independent comparison so a wrong guess does not leak how much of the token matched.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = 0u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0 && a.len() == b.len()
}

pub fn url(port: u16, token: &str) -> String {
    format!("http://127.0.0.1:{port}/?k={token}")
}

/// The link to open from another of your own devices once a private-network proxy publishes Steelwire under `host`.
pub fn remote_url(host: &str, token: &str) -> String {
    format!("https://{host}/?k={token}")
}

/// A QR code's modules, for drawing: `size` × `size`, row by row, `true` for dark.
#[derive(Debug, serde::Serialize)]
pub struct QrMatrix {
    pub size: usize,
    pub dark: Vec<bool>,
}

/// The QR code for a remote link, so a phone can open it with its camera (Settings › Remote Access). It is drawn on
/// this computer; nothing is sent anywhere. Only an https link of reasonable length is encoded.
pub fn qr_matrix(link: &str) -> Result<QrMatrix, String> {
    if !link.starts_with("https://") || link.len() > 512 {
        return Err("Only a remote link can be shown as a QR code".into());
    }
    let code = qrcode::QrCode::with_error_correction_level(link.as_bytes(), qrcode::EcLevel::M).map_err(|e| e.to_string())?;
    let dark = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Ok(QrMatrix { size: code.width(), dark })
}

// ---------- request guard ----------

const LOOPBACK: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

/// Split "name" or "name:port" (IPv6 literals keep their brackets). A trailing dot (the fully-qualified form,
/// `my-pc.tailnet.ts.net.`) names the same host, so it is dropped.
fn split_host(h: &str) -> (String, Option<u16>) {
    let h = h.trim().to_ascii_lowercase();
    if let Some(end) = h.find(']') {
        let port = h[end + 1..].strip_prefix(':').and_then(|p| p.parse().ok());
        return (h[..=end].to_string(), port);
    }
    let (name, port) = match h.rsplit_once(':') {
        Some((name, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => (name.to_string(), p.parse().ok()),
        _ => (h, None),
    };
    (name.strip_suffix('.').map(str::to_string).unwrap_or(name), port)
}

fn is_loopback(name: &str) -> bool {
    LOOPBACK.contains(&name)
}

/// Headers a reverse proxy adds (Tailscale serve among them) and a browser on this computer never sends.
const PROXY_HEADERS: [&str; 6] = ["x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "forwarded", "via", "tailscale-user-login"];

/// Did this request come through a private-network proxy rather than from a browser on this computer? Either it names an
/// allowed non-loopback host (the guard has already refused any other), or it carries a proxy's forwarding headers. The
/// second check matters because a client behind the proxy chooses its own Host header: one claiming "127.0.0.1" would
/// otherwise look local, while the forwarding headers are added by the proxy itself and can't be left off.
fn is_remote(headers: &HeaderMap) -> bool {
    let named_remote = headers.get(header::HOST).and_then(|v| v.to_str().ok()).map(|h| !is_loopback(&split_host(h).0)).unwrap_or(true);
    named_remote || PROXY_HEADERS.iter().any(|h| headers.contains_key(*h))
}

/// Files anyone who can reach the server may fetch without the secret: the brand icons only.
const PUBLIC_ICONS: [&str; 2] = ["/favicon.svg", "/apple-touch-icon.png"];

/// What a remote session is told when it tries to change something.
pub const READ_ONLY_MSG: &str = "This is a read-only remote session. Settings, keys, sources and saved data can only be changed on the PC running Steelwire.";

/// Is this Host (or Origin authority) one we answer to? Loopback names must carry our own port; an allowed private-network
/// name may omit it (a proxy on the default HTTPS port) or carry 443 or our port. Anything else, including look-alikes, is refused.
fn authority_ok(authority: &str, port: u16, hosts: &[String]) -> bool {
    let (name, p) = split_host(authority);
    if name.is_empty() {
        return false;
    }
    if is_loopback(&name) {
        return p == Some(port);
    }
    hosts.contains(&name) && (matches!(p, None | Some(443)) || p == Some(port))
}

fn host_ok(headers: &HeaderMap, port: u16, hosts: &[String]) -> bool {
    headers.get(header::HOST).and_then(|v| v.to_str().ok()).map(|h| authority_ok(h, port, hosts)).unwrap_or(false)
}

fn origin_ok(headers: &HeaderMap, port: u16, hosts: &[String]) -> bool {
    let Some(o) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return true };
    let o = o.to_ascii_lowercase();
    let (scheme, rest) = match o.split_once("://") {
        Some(x) => x,
        None => return false,
    };
    let (name, _) = split_host(rest);
    if is_loopback(&name) {
        return scheme == "http" && authority_ok(rest, port, hosts);
    }
    (scheme == "https" || scheme == "http") && authority_ok(rest, port, hosts)
}

/// Should the session cookie be marked Secure? Yes whenever the page is reached over HTTPS: through a private-network
/// proxy (any non-loopback host name) or when the proxy says so. Plain loopback http keeps a normal cookie so it still works.
fn cookie_secure(headers: &HeaderMap) -> bool {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).map(|h| split_host(h).0).unwrap_or_default();
    let forwarded_https = headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).map(|v| v.eq_ignore_ascii_case("https")).unwrap_or(false);
    !is_loopback(&host) || forwarded_https
}

/// Parse and validate the allowed private-network hostnames: plain DNS names only (no IP addresses, no wildcards, no
/// ports, no schemes, no localhost), lower-cased, de-duplicated, at most 5. Accepts commas, spaces or newlines as separators.
pub fn parse_hosts(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for tok in raw.split(|c: char| c == ',' || c.is_whitespace()).map(str::trim).filter(|t| !t.is_empty()) {
        let h = tok.to_ascii_lowercase();
        let h = h.strip_suffix('.').unwrap_or(&h).to_string(); // the fully-qualified form names the same host
        let label_ok =
            |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if h.len() > 253 || !h.contains('.') || !h.split('.').all(label_ok) {
            return Err(format!(
                "“{tok}” is not a valid host name. Use a name such as my-pc.tailnet-name.ts.net (no http://, no port, no wildcards, no IP addresses)."
            ));
        }
        if h.split('.').all(|l| l.chars().all(|c| c.is_ascii_digit())) {
            return Err(format!("“{tok}” is an IP address. Use the machine's name instead (for Tailscale: its MagicDNS name)."));
        }
        if is_loopback(&h) || h.ends_with(".localhost") {
            return Err("localhost is always allowed and does not need to be listed.".into());
        }
        if !out.contains(&h) {
            out.push(h);
        }
    }
    if out.len() > 5 {
        return Err("Allow at most 5 host names.".into());
    }
    Ok(out)
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == COOKIE).map(|(_, v)| v.to_string())
}

fn authed(headers: &HeaderMap, token: &str) -> bool {
    let from_cookie = cookie_token(headers).map(|c| same(&c, token)).unwrap_or(false);
    let from_header = headers.get("x-steelwire-token").and_then(|v| v.to_str().ok()).map(|h| same(h, token)).unwrap_or(false);
    from_cookie || from_header
}

fn query_key(req: &Request) -> Option<String> {
    req.uri().query()?.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == "k").map(|(_, v)| v.to_string())
}

/// The refusal for an unknown Host, naming the host the request arrived under so the user can compare it with the
/// name saved in Settings. The name is echoed only when it is a plain host name (letters, digits, `.`, `-`, `:`,
/// brackets, at most 255 characters), and the reply is plain text.
fn refused_host_msg(headers: &HeaderMap) -> String {
    let base = "Steelwire only answers on 127.0.0.1 and on host names you allowed in Settings.";
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    let plain = !host.is_empty() && host.len() <= 255 && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if plain {
        format!("{base} This request arrived as “{host}”. In Steelwire, open Settings, Remote Access, enter that name (without the port) and press Save Name.")
    } else {
        base.to_string()
    }
}

/// The page the secret link answers with: it stores the session cookie (set on the response) and moves on to the app.
const SIGN_IN_PAGE: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><meta http-equiv=\"refresh\" content=\"0;url=/\"><title>Steelwire</title></head><body><p>Opening Steelwire…</p><p><a href=\"/\">Continue</a></p></body></html>";

fn deny(code: StatusCode, msg: &str) -> Response {
    (code, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], msg.to_string()).into_response()
}

async fn guard(State(st): State<Arc<WebState>>, req: Request, next: Next) -> Response {
    if *st.stop.borrow() {
        let mut r = deny(StatusCode::SERVICE_UNAVAILABLE, "The web interface has been switched off.");
        r.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("close"));
        return r;
    }
    let h = req.headers();
    if !host_ok(h, st.port, &st.hosts) {
        return deny(StatusCode::FORBIDDEN, &refused_host_msg(h));
    }
    let mutating = !matches!(*req.method(), Method::GET | Method::HEAD);
    if mutating && !origin_ok(h, st.port, &st.hosts) {
        return deny(StatusCode::FORBIDDEN, "Cross-site requests are not allowed.");
    }
    if let Some(site) = h.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        if mutating && site != "same-origin" {
            return deny(StatusCode::FORBIDDEN, "Cross-site requests are not allowed.");
        }
    }

    // bootstrap: the link from Settings carries the token once; swap it for a cookie and drop it from the address bar.
    // The answer is a tiny page that moves on to "/" by itself rather than a redirect: a link tapped in another app
    // (Messages, Mail, Notes on an iPhone) starts a cross-site navigation, and browsers keep treating a redirect that
    // follows it as cross-site, so the SameSite=Strict cookie would be left off the very next request. A navigation
    // that this page starts itself is same-site, so the cookie goes with it. No script (the page allows none).
    if req.method() == Method::GET && req.uri().path() == "/" {
        if let Some(k) = query_key(&req) {
            if same(&k, &st.token) {
                let secure = if cookie_secure(h) { "; Secure" } else { "" };
                let cookie = format!("{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=31536000{secure}", st.token);
                return Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                    .header(header::SET_COOKIE, cookie)
                    .header(header::CACHE_CONTROL, "no-store")
                    .header("referrer-policy", "no-referrer")
                    .header("x-content-type-options", "nosniff")
                    .header("x-frame-options", "DENY")
                    .header("content-security-policy", "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
                    .body(Body::from(SIGN_IN_PAGE))
                    .unwrap_or_else(|_| deny(StatusCode::INTERNAL_SERVER_ERROR, "error"));
            }
            return deny(
                StatusCode::UNAUTHORIZED,
                "This link's secret is out of date: a new secret link was made in Steelwire since it was copied. Copy the link from Steelwire again (Settings, Remote Access).",
            );
        }
    }
    // the page and Home Screen icons are served without the secret: a phone fetches the Home Screen icon without the
    // session cookie, and they are the same public brand images that ship in the installer
    let public_icon = req.method() == Method::GET && PUBLIC_ICONS.contains(&req.uri().path());
    if !public_icon && !authed(h, &st.token) {
        return deny(
            StatusCode::UNAUTHORIZED,
            "Open Steelwire's web interface from the link in Steelwire (Settings, Remote Access). That link carries the secret that lets this browser in. If you just opened that link, reload this page once.",
        );
    }

    let is_api = req.uri().path().starts_with("/api/");
    let mut res = next.run(req).await;
    let hd = res.headers_mut();
    hd.insert("content-security-policy", HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"));
    hd.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    hd.insert("x-frame-options", HeaderValue::from_static("DENY"));
    hd.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    hd.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    hd.insert(header::CACHE_CONTROL, HeaderValue::from_static(if is_api { "no-store" } else { "no-cache" }));
    res
}

// ---------- routes ----------

async fn info(State(st): State<Arc<WebState>>, headers: HeaderMap) -> Json<Value> {
    Json(json!({ "headless": st.headless, "version": env!("CARGO_PKG_VERSION"), "read_only": is_remote(&headers) }))
}

async fn invoke(State(st): State<Arc<WebState>>, headers: HeaderMap, Path(cmd): Path<String>, body: Bytes) -> Response {
    if is_remote(&headers) && !dispatch::REMOTE_COMMANDS.contains(&cmd.as_str()) {
        return (StatusCode::FORBIDDEN, Json(json!({ "err": READ_ONLY_MSG }))).into_response();
    }
    let args: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "err": format!("Bad request body: {e}") }))).into_response(),
        }
    };
    if !dispatch::COMMANDS.contains(&cmd.as_str()) {
        return (StatusCode::NOT_FOUND, Json(json!({ "err": format!("Unknown command: {cmd}") }))).into_response();
    }
    match dispatch::call(&st.shared, &cmd, args).await {
        Ok(v) => Json(json!({ "ok": v })).into_response(),
        Err(e) => Json(json!({ "err": e })).into_response(),
    }
}

async fn events(State(st): State<Arc<WebState>>) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let mut stop = st.stop.clone();
    let live = futures_util::StreamExt::take_until(BroadcastStream::new(st.shared.subscribe()), async move {
        let _ = stop.wait_for(|s| *s).await;
    });
    let stream = futures_util::StreamExt::filter_map(live, |r| async move { r.ok().map(|e| Ok(Event::default().event(e.name).data(e.payload.to_string()))) });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn quit(State(st): State<Arc<WebState>>, headers: HeaderMap) -> Response {
    if is_remote(&headers) {
        return deny(StatusCode::FORBIDDEN, READ_ONLY_MSG);
    }
    if !st.headless {
        return deny(StatusCode::FORBIDDEN, "Steelwire has its own window; close that instead.");
    }
    (st.quit)();
    StatusCode::NO_CONTENT.into_response()
}

async fn assets(State(st): State<Arc<WebState>>, req: Request) -> Response {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return deny(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed");
    }
    let path = req.uri().path().trim_start_matches('/');
    if path.split('/').any(|s| s == ".." || s.contains('\\')) {
        return deny(StatusCode::BAD_REQUEST, "Bad path");
    }
    let wanted = if path.is_empty() { "index.html" } else { path };
    let found = (st.assets)(wanted).or_else(|| (!wanted.rsplit('/').next().unwrap_or("").contains('.')).then(|| (st.assets)("index.html")).flatten());
    match found {
        Some(a) => Response::builder()
            .header(header::CONTENT_TYPE, a.mime)
            .body(Body::from(a.bytes))
            .unwrap_or_else(|_| deny(StatusCode::INTERNAL_SERVER_ERROR, "error")),
        None => deny(StatusCode::NOT_FOUND, "Not found"),
    }
}

pub fn router(state: Arc<WebState>) -> Router {
    Router::new()
        .route("/api/info", get(info))
        .route("/api/invoke/{cmd}", post(invoke))
        .route("/api/events", get(events))
        .route("/api/quit", post(quit))
        .fallback(assets)
        .layer(axum::extract::DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

/// Serve until the state's stop signal fires. The listener is already bound, so a busy port is reported to the user
/// before anything starts.
pub async fn serve(state: Arc<WebState>, listener: tokio::net::TcpListener) {
    let mut stop = state.stop.clone();
    let _ = axum::serve(listener, router(state))
        .with_graceful_shutdown(async move {
            let _ = stop.wait_for(|s| *s).await;
        })
        .await;
}

pub async fn bind(port: u16) -> Result<tokio::net::TcpListener, String> {
    tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse => format!("Port {port} is already in use (another copy of Steelwire, or another program). Pick a different port."),
        _ => format!("Could not start the web interface on port {port}: {e}"),
    })
}

#[cfg(test)]
mod tests;
