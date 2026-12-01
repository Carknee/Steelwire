//! Minimal local Ollama client: connection status, installed-model discovery, chat, and downloading one of the
//! recommended models (Ollama itself fetches it from its library).
//!
//! Ollama is optional. Only loopback addresses are accepted so investigation data can never be
//! sent to a remote AI service through this module.

use crate::error::{invalid, AppResult};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use url::{Host, Url};

pub fn validate_base_url(s: &str) -> AppResult<Url> {
    let url = match Url::parse(s.trim()) {
        Ok(u) => u,
        Err(_) => return invalid("Invalid Ollama URL"),
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return invalid("Ollama URL must use http or https");
    }
    let loopback = match url.host() {
        Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    if !loopback {
        return invalid("Ollama must run on this machine (localhost / 127.0.0.1 / ::1). Remote AI endpoints are not supported.");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return invalid("Ollama URL must not contain credentials");
    }
    Ok(url)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ModelInfo {
    pub name: String,
    pub size: Option<u64>,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct OllamaStatus {
    pub reachable: bool,
    pub url: String,
    pub models: Vec<ModelInfo>,
    pub error: Option<String>,
}

#[derive(Deserialize)]
struct Tags {
    models: Vec<TagModel>,
}
#[derive(Deserialize)]
struct TagModel {
    name: String,
    size: Option<u64>,
    details: Option<TagDetails>,
}
#[derive(Deserialize)]
struct TagDetails {
    parameter_size: Option<String>,
    quantization_level: Option<String>,
}

pub fn parse_tags(body: &[u8]) -> AppResult<Vec<ModelInfo>> {
    let t: Tags = serde_json::from_slice(body)?;
    Ok(t.models
        .into_iter()
        .map(|m| ModelInfo {
            name: m.name,
            size: m.size,
            parameter_size: m.details.as_ref().and_then(|d| d.parameter_size.clone()),
            quantization: m.details.and_then(|d| d.quantization_level),
        })
        .collect())
}

pub async fn status(base_url: &str) -> OllamaStatus {
    let fail = |url: &str, e: String| OllamaStatus { reachable: false, url: url.to_string(), models: vec![], error: Some(e) };
    let url = match validate_base_url(base_url) {
        Ok(u) => u,
        Err(e) => return fail(base_url, e.to_string()),
    };
    let endpoint = match url.join("api/tags") {
        Ok(u) => u,
        Err(e) => return fail(base_url, e.to_string()),
    };
    // Local-only client: no proxy, no redirects, short timeout.
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(4)).redirect(reqwest::redirect::Policy::none()).no_proxy().build() {
        Ok(c) => c,
        Err(e) => return fail(base_url, e.to_string()),
    };
    match client.get(endpoint).send().await {
        Ok(resp) if resp.status().is_success() => match resp.bytes().await {
            Ok(b) if b.len() < 4 * 1024 * 1024 => match parse_tags(&b) {
                Ok(models) => OllamaStatus { reachable: true, url: base_url.to_string(), models, error: None },
                Err(e) => fail(base_url, format!("Unexpected response from Ollama: {e}")),
            },
            Ok(_) => fail(base_url, "Response from Ollama was too large".into()),
            Err(e) => fail(base_url, e.to_string()),
        },
        Ok(resp) => fail(base_url, format!("Ollama returned HTTP {}", resp.status())),
        Err(_) => fail(base_url, "Ollama is not reachable. Start Ollama to enable optional AI features.".into()),
    }
}

// ---------- downloading a model ----------

/// The models Steelwire offers to download, with their approximate download size. Only these can be pulled from the
/// app (a fixed list, so nothing typed or sent by a page can make Ollama fetch something else).
pub const RECOMMENDED: &[(&str, &str)] = &[("qwen3:4b", "2.5 GB"), ("qwen3:8b", "5.2 GB")];

/// Progress Ollama reports while downloading a model.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PullProgress {
    pub status: String,
    pub completed: Option<u64>,
    pub total: Option<u64>,
}

/// Text from Ollama shown to the user: control characters dropped, and kept short.
fn tidy(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(240).collect::<String>().trim().to_string()
}

/// One line of Ollama's streamed pull progress (newline-delimited JSON). `Ok(None)` for a line to ignore; `Err` with a
/// user-presentable message when Ollama reports an error.
pub fn parse_pull_line(line: &[u8]) -> Result<Option<PullProgress>, String> {
    #[derive(Deserialize)]
    struct Line {
        status: Option<String>,
        completed: Option<u64>,
        total: Option<u64>,
        error: Option<String>,
    }
    let Ok(l) = serde_json::from_slice::<Line>(line) else { return Ok(None) };
    if let Some(e) = l.error {
        return Err(format!("Ollama couldn't download the model: {}", tidy(&e)));
    }
    Ok(l.status.map(|status| PullProgress { status: tidy(&status), completed: l.completed, total: l.total }))
}

/// Ask the local Ollama to download `model` (one of `RECOMMENDED`), calling `on_progress` as it reports progress.
/// Steelwire only talks to Ollama on this computer; Ollama does the download. Errors are user-presentable.
pub async fn pull(base_url: &str, model: &str, mut on_progress: impl FnMut(PullProgress)) -> Result<(), String> {
    if !RECOMMENDED.iter().any(|(m, _)| *m == model) {
        return Err("That model isn't one Steelwire offers to download".into());
    }
    let url = validate_base_url(base_url).map_err(|e| e.to_string())?;
    let endpoint = url.join("api/pull").map_err(|e| e.to_string())?;
    // no overall timeout (a 5 GB download takes a while); a stalled stream is caught below instead
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .post(endpoint)
        .json(&serde_json::json!({ "model": model, "stream": true }))
        .send()
        .await
        .map_err(|e| if e.is_connect() { "Ollama is not reachable. Start Ollama and try again." } else { "Could not talk to Ollama" }.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Ollama returned HTTP {}", resp.status()));
    }
    let mut buf: Vec<u8> = Vec::new();
    let mut success = false;
    let mut handle = |line: &[u8], success: &mut bool| -> Result<(), String> {
        if let Some(p) = parse_pull_line(line)? {
            *success |= p.status == "success";
            on_progress(p);
        }
        Ok(())
    };
    loop {
        let chunk = tokio::time::timeout(Duration::from_secs(180), resp.chunk())
            .await
            .map_err(|_| "Ollama stopped reporting progress. Check your internet connection and try again.".to_string())?
            .map_err(|_| "The download was interrupted. Try again.".to_string())?;
        let Some(chunk) = chunk else { break };
        buf.extend_from_slice(&chunk);
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            handle(&line, &mut success)?;
        }
        if buf.len() > 64 * 1024 {
            return Err("Unexpected response from Ollama".into());
        }
    }
    if !buf.is_empty() {
        handle(&buf, &mut success)?;
    }
    if success {
        Ok(())
    } else {
        Err("The download didn't finish. Try again.".into())
    }
}

// ---------- chat ----------

pub const MAX_CHAT_RESPONSE: usize = 2 * 1024 * 1024;

pub fn build_chat_body(model: &str, messages: &[(&str, &str)], format: Option<&serde_json::Value>, num_ctx: u32, think: bool) -> serde_json::Value {
    let mut body = serde_json::json!({
        "model": model,
        "stream": false,
        "think": think,
        "messages": messages.iter().map(|(r, c)| serde_json::json!({"role": r, "content": c})).collect::<Vec<_>>(),
        "options": {"temperature": 0.2, "num_ctx": num_ctx},
    });
    if let Some(f) = format {
        body["format"] = f.clone();
    }
    body
}

/// Remove any `<think>…</think>` reasoning block some models include in the content.
pub fn strip_think(s: &str) -> String {
    let mut out = s.to_string();
    // Balanced <think>…</think> blocks first, keeping any surrounding text.
    while let (Some(a), Some(b)) = (out.find("<think>"), out.find("</think>")) {
        if b < a {
            break;
        }
        out.replace_range(a..b + "</think>".len(), "");
    }
    // Some models emit reasoning without an opening tag; the answer is whatever follows the last closing tag.
    if let Some(i) = out.rfind("</think>") {
        out = out[i + "</think>".len()..].to_string();
    }
    out.trim().to_string()
}

pub fn parse_chat_response(body: &[u8]) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Resp {
        message: Option<Msg>,
        error: Option<String>,
    }
    #[derive(Deserialize)]
    struct Msg {
        content: String,
    }
    let r: Resp = serde_json::from_slice(body).map_err(|_| "Ollama returned a response Steelwire could not understand".to_string())?;
    if let Some(e) = r.error {
        return Err(format!("Ollama error: {e}"));
    }
    let content = strip_think(&r.message.ok_or("Ollama response had no message")?.content);
    if content.is_empty() {
        return Err("The model returned an empty answer".into());
    }
    Ok(content)
}

/// One non-streaming chat request to a local Ollama. Errors are user-presentable.
pub async fn chat(base_url: &str, model: &str, messages: &[(&str, &str)], format: Option<&serde_json::Value>, num_ctx: u32) -> Result<String, String> {
    let url = validate_base_url(base_url).map_err(|e| e.to_string())?;
    let endpoint = url.join("api/chat").map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(600)) // large local models can take minutes on first load
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?;
    let send = |body: serde_json::Value| {
        let req = client.post(endpoint.clone()).json(&body);
        async move {
            let resp = req.send().await.map_err(|e| {
                if e.is_connect() {
                    "Ollama is not reachable. Start Ollama and try again.".to_string()
                } else if e.is_timeout() {
                    "The model did not answer in time. It may still be loading; try again.".to_string()
                } else {
                    "Could not talk to Ollama".to_string()
                }
            })?;
            let status = resp.status();
            let bytes = resp.bytes().await.map_err(|_| "Connection to Ollama was interrupted".to_string())?;
            if bytes.len() > MAX_CHAT_RESPONSE {
                return Err("Ollama response was too large".to_string());
            }
            Ok((status, bytes))
        }
    };
    let (mut status, mut bytes) = send(build_chat_body(model, messages, format, num_ctx, false)).await?;
    // Models without thinking support reject the `think` option: retry once without it.
    if status.as_u16() == 400 && String::from_utf8_lossy(&bytes).contains("think") {
        let mut b = build_chat_body(model, messages, format, num_ctx, false);
        if let Some(o) = b.as_object_mut() {
            o.remove("think");
        }
        (status, bytes) = send(b).await?;
    }
    if status.is_success() {
        return parse_chat_response(&bytes);
    }
    Err(match status.as_u16() {
        404 => format!("Model “{model}” is not installed in Ollama."),
        _ => parse_chat_response(&bytes).err().unwrap_or_else(|| format!("Ollama returned HTTP {status}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pull_progress_lines_are_read_and_errors_reported() {
        assert_eq!(
            parse_pull_line(br#"{"status":"pulling manifest"}"#),
            Ok(Some(PullProgress { status: "pulling manifest".into(), completed: None, total: None }))
        );
        assert_eq!(
            parse_pull_line(br#"{"status":"pulling 3f8eb4da87fa","digest":"sha256:3f8e","total":2497276416,"completed":10485760}"#),
            Ok(Some(PullProgress { status: "pulling 3f8eb4da87fa".into(), completed: Some(10485760), total: Some(2497276416) }))
        );
        assert_eq!(parse_pull_line(br#"{"status":"success"}"#).unwrap().unwrap().status, "success");
        assert_eq!(parse_pull_line(b"not json"), Ok(None));
        let err = parse_pull_line(br#"{"error":"pull model manifest: file does not exist\u0007"}"#).unwrap_err();
        assert!(err.contains("file does not exist") && !err.contains('\u{7}'), "{err}");
    }

    #[tokio::test]
    async fn only_the_recommended_models_can_be_pulled() {
        let err = pull("http://127.0.0.1:9", "evil/model:latest", |_| {}).await.unwrap_err();
        assert!(err.contains("isn't one Steelwire offers"), "{err}");
        let err = pull("http://example.com", "qwen3:4b", |_| {}).await.unwrap_err();
        assert!(err.contains("must run on this machine"), "{err}");
    }

    /// Minimal one-shot HTTP server on loopback for exercising `chat` without Ollama.
    async fn serve_once(status: &'static str, body: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = vec![0u8; 65536];
            let _ = s.read(&mut buf).await;
            let resp = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = s.write_all(resp.as_bytes()).await;
        });
        format!("http://127.0.0.1:{}", addr.port())
    }

    #[tokio::test]
    async fn chat_returns_content_and_strips_reasoning() {
        let url = serve_once("200 OK", r#"{"message":{"role":"assistant","content":"<think>hidden</think>Answer [E1]"}}"#).await;
        assert_eq!(chat(&url, "m", &[("user", "hi")], None, 2048).await.unwrap(), "Answer [E1]");
    }

    #[tokio::test]
    async fn chat_reports_missing_model_unreachable_server_and_garbage() {
        let url = serve_once("404 Not Found", r#"{"error":"model 'x' not found"}"#).await;
        assert!(chat(&url, "x", &[("user", "hi")], None, 2048).await.unwrap_err().contains("not installed"));
        let url = serve_once("200 OK", "not json").await;
        assert!(chat(&url, "x", &[("user", "hi")], None, 2048).await.is_err());
        let url = serve_once("200 OK", r#"{"message":{"content":"   "}}"#).await;
        assert!(chat(&url, "x", &[("user", "hi")], None, 2048).await.unwrap_err().contains("empty"));
        // Nothing listening here.
        let e = chat("http://127.0.0.1:9", "x", &[("user", "hi")], None, 2048).await.unwrap_err();
        assert!(e.contains("not reachable"), "{e}");
        // Remote endpoints are refused before any request is made.
        assert!(chat("https://example.com", "x", &[("user", "hi")], None, 2048).await.is_err());
    }

    #[tokio::test]
    async fn pull_streams_progress_until_success_and_reports_errors() {
        let url = serve_once(
            "200 OK",
            "{\"status\":\"pulling manifest\"}\n{\"status\":\"pulling abc\",\"total\":100,\"completed\":40}\n{\"status\":\"pulling abc\",\"total\":100,\"completed\":100}\n{\"status\":\"success\"}\n",
        )
        .await;
        let mut seen = Vec::new();
        pull(&url, "qwen3:4b", |p| seen.push(p)).await.unwrap();
        assert_eq!(seen.len(), 4);
        assert_eq!(seen[1].completed, Some(40));
        assert_eq!(seen[3].status, "success");
        // Ollama reports an error part-way (e.g. no internet)
        let url = serve_once("200 OK", "{\"status\":\"pulling manifest\"}\n{\"error\":\"dial tcp: lookup registry.ollama.ai: no such host\"}\n").await;
        assert!(pull(&url, "qwen3:4b", |_| {}).await.unwrap_err().contains("no such host"));
        // the stream ends without "success"
        let url = serve_once("200 OK", "{\"status\":\"pulling manifest\"}\n").await;
        assert!(pull(&url, "qwen3:8b", |_| {}).await.unwrap_err().contains("didn't finish"));
        let e = pull("http://127.0.0.1:9", "qwen3:4b", |_| {}).await.unwrap_err();
        assert!(e.contains("not reachable"), "{e}");
    }

    #[test]
    fn request_body_shape() {
        let schema = serde_json::json!({"type": "object"});
        let b = build_chat_body("qwen", &[("system", "s"), ("user", "u")], Some(&schema), 8192, false);
        assert_eq!(b["stream"], false);
        assert_eq!(b["think"], false);
        assert_eq!(b["messages"][1]["content"], "u");
        assert_eq!(b["options"]["num_ctx"], 8192);
        assert_eq!(b["format"]["type"], "object");
        assert_eq!(strip_think("a<think>x</think>b"), "ab");
        assert_eq!(
            strip_think(
                "reasoning without opener
</think>

Final answer"
            ),
            "Final answer"
        );
    }

    #[test]
    fn only_loopback_urls_are_accepted() {
        assert!(validate_base_url("http://localhost:11434").is_ok());
        assert!(validate_base_url("http://127.0.0.1:11434").is_ok());
        assert!(validate_base_url("http://[::1]:11434").is_ok());
        assert!(validate_base_url("http://192.168.1.5:11434").is_err());
        assert!(validate_base_url("https://example.com").is_err());
        assert!(validate_base_url("ftp://localhost").is_err());
        assert!(validate_base_url("http://user:pw@localhost").is_err());
    }

    #[test]
    fn parses_tags_response() {
        let body = br#"{"models":[{"name":"qwen3:30b","size":18556699314,"details":{"parameter_size":"30.5B","quantization_level":"Q4_K_M"}},{"name":"x"}]}"#;
        let m = parse_tags(body).unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].parameter_size.as_deref(), Some("30.5B"));
        assert!(m[1].quantization.is_none());
        assert!(parse_tags(b"not json").is_err());
    }
}
