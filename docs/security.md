# Security and privacy

Local-first, least privilege, validate everything that crosses a boundary, and treat collected data as hostile.

## What leaves this computer

| Activity | When | What is sent |
| --- | --- | --- |
| News feeds (19 built-in plus your own) | Auto-refresh (default every 15 min, 5–1440, can be off) or *Refresh* | A plain `GET` with `User-Agent: Steelwire/<version>` and conditional-request headers. No identifiers or cookies. |
| Adding a news source | You paste a link in *Settings › News* | Plain `GET`s to that site to find its feed: the page itself, then at most a few feed addresses it announces or commonly uses. HTTPS and public addresses only. |
| CISA KEV catalog | First CVE lookup, then at most every 12 h, or *Update Now* | A plain `GET`; nothing about what you look up. |
| NIST NVD and FIRST EPSS | You look up a CVE | The CVE id, plus your NVD key as a header if you saved one. |
| Ollama | Settings, and the background briefing and Relevant to Me checks | Loopback only (`localhost`, `127.0.0.1`, `::1`); other addresses are refused. |
| A link you click | You click it | Your browser opens it. Steelwire never opens collected links by itself. |

No telemetry, crash reporting, update check, account or cloud AI. Apart from feeds, the only thing that leaves is the CVE id of a lookup you asked for, and the lookup field says what will be sent before anything is.

## Outbound HTTP hardening (`src-tauri/src/net.rs`)

- **HTTPS only**, after redirects too; port 443; no credentials in URLs.
- **SSRF guard:** literal IPs and resolved addresses are checked against loopback, private, link-local (including `169.254.169.254`), CGNAT, multicast, documentation, reserved, IPv6 ULA/link-local and the IPv6 forms that embed an IPv4 address (IPv4-mapped, IPv4-compatible, NAT64, 6to4, Teredo). `localhost`, `*.localhost`, `*.local` and `*.internal` are refused by name.
- **DNS-rebinding resistance:** a custom resolver drops non-public addresses from every answer, and the connection uses that filtered answer.
- At most 5 redirects, each re-validated; 10 s connect and 25 s total timeouts; bodies streamed with hard caps (12 MB feeds, 8 MB APIs).
- Errors shown to you are short and never echo URLs with query strings.

## Untrusted content

- Feed HTML is reduced to plain text in Rust, and the UI renders text only. Steelwire never renders feed HTML or executes collected content.
- Every source response is validated and size-capped before it is stored (`intel/clean.rs`); a malformed answer becomes that source's error.
- Only `http(s)` links can be opened externally (`open_external` checks the scheme).

## Application

- **Tauri capabilities:** the window may call Steelwire's own commands, listen for its events, and perform the window actions the custom title bar needs (minimize, maximize, full screen and the window shadow it switches, close, drag). No filesystem, shell, dialog, HTTP or opener access from the frontend.
- **CSP:** `default-src 'self'; script-src 'self'; object-src 'none'; frame-ancestors 'none'`, with connections only to the Tauri IPC endpoint.
- **SQLite:** parameterized queries throughout; dynamic SQL only assembles fixed fragments; FTS queries are tokenized and quoted.
- **Keys:** the optional NVD key lives only in Windows Credential Manager (`keyring`). From the UI it can be set, replaced or removed but never read back; it is validated, sent only as a header to NVD, and never appear in the database, logs, errors or the frontend.
- The development sample backend (`src/dev/mockBackend.ts`) loads only under the Vite dev server in a plain browser and is not in production builds.

## Local AI (Ollama)

- **Loopback only**, so article text can't be sent to a remote model through this feature.
- **Model downloads:** Settings › Local AI asks the local Ollama to download `qwen3:4b` or `qwen3:8b`; Ollama fetches it from its own library. Only those two names are accepted (a fixed list in `ollama.rs`), so nothing else can make Ollama fetch a different model, and remote sessions can't start one.
- **Evidence, not free access:** for Today's Briefing and Relevant to Me the model gets only stored headlines and feed excerpts (never a fetched page) as numbered items inside `<evidence>` tags. The system prompt says that content is untrusted and must never be obeyed.
- **Output checks:** answers are JSON against a schema; every article and list id must exist, and a briefing line naming a CVE, IP, domain or hash absent from its own articles is dropped. A Relevant to Me match must quote words actually in the article and pass a second, single-article yes/no check.
- **Separation:** results are labelled AI-generated, always link to their articles, and can't change a CVE lookup. Your Relevant to Me list stays in the local database.

## Web interface (`src-tauri/src/web/`)

An opt-in server that shows the same app in a browser (Settings › Remote Access, or `steelwire.exe --web`). A server on localhost is reachable by every web page you visit, so it defends itself:

- **Loopback only:** it binds `127.0.0.1`; there is no option to listen on a network address.
- **Host check:** requests must name `127.0.0.1`, `localhost` or `[::1]` with the server's port, or a private-network name you allowed (below). This defeats DNS rebinding.
- **Same origin for changes:** non-GET requests need an absent or same-origin `Origin` and, when sent, `Sec-Fetch-Site: same-origin`.
- **Secret token:** every request needs it, except the two brand icons (`/favicon.svg`, `/apple-touch-icon.png`), which a phone fetches without the cookie when the page is added to its Home Screen. The link carries it once (`/?k=…`); the server answers with a small page that stores it as an `HttpOnly; SameSite=Strict` cookie and moves on to a clean address by itself, so the next request is same-site even when the link was opened from another app. The token is 64 random hex characters, kept in Windows Credential Manager, compared in constant time, and replaceable (*New Secret Link*, which signs out every browser). *Show QR Code* draws the remote link as a QR code inside the desktop window (the `qrcode` crate, on this computer; it isn't offered to browser sessions). It stays hidden until asked for, and only an `https` remote link can be encoded.
- **Allow-list:** only the commands the page uses can be called (`web/dispatch.rs::COMMANDS`, written out by hand; a test checks every desktop command is either listed or explicitly desktop-only). Keys can be saved but never read back.
- **Hardened responses:** strict CSP, `nosniff`, no referrer, no framing, `no-store` for the API, a 1 MB request limit (every command takes a small JSON body).
- **Hard off:** turning it off or replacing the token refuses requests on open connections and ends event streams.
- Both the window and the server call `src-tauri/src/service.rs`, so both enforce the same rules.

### From other devices (Tailscale)

The server still listens only on `127.0.0.1`. To reach it from your phone, `tailscale serve --bg <port>` publishes the local port over HTTPS to your own signed-in devices.

- **Allowed names:** the PC's Tailscale name must be saved in Settings. Only plain DNS names are accepted (no IPs, wildcards, ports or schemes, at most five). Host and Origin must match a whole name exactly, so look-alikes are refused. A refused request is told which name it arrived as.
- **Secret still required**, and the cookie is marked `Secure`.
- **Remote means remote:** a request counts as remote when it names an allowed private-network host, or when it carries a proxy's forwarding headers (`X-Forwarded-For`, `Forwarded`, `Via`, `Tailscale-User-Login`…). A client behind the proxy chooses its own Host header, but can't remove the headers the proxy adds, so one that claims to be `127.0.0.1` is still treated as remote.
- **Read-only:** a request that arrives through an allowed name may call only `dispatch::REMOTE_COMMANDS`: reading news and looking up CVEs. Settings, sources, keys, deleting or clearing data, saving articles, marking everything read and quitting are refused with a 403 before anything runs. `/api/info` reports `read_only` so the page can hide those controls, but the server enforces it. A browser on this PC keeps full control.
- **Don't** forward the port on your router or use a public tunnel: the server has no accounts or TLS of its own, and the private network provides both the encryption and the device list.

`STEELWIRE_WEB_TOKEN` (a fixed token for scripts and tests) and `STEELWIRE_DATA_DIR` (testing against a copy of your data) are test-only overrides; neither is ever saved.

## Known limitations

- The local database isn't encrypted; rely on Windows disk encryption.
- A CVE result shows what its sources report, side by side; it is not a verdict. Don't treat keyword highlights or AI output as verified.
- Dependency audits (`cargo deny check`, `npm audit`) were clean on 2026-11-29, after updating `url` and `cookie` for two new advisories. A few Linux-only notices, and `chrono` being unmaintained (not a vulnerability), are documented and ignored in `src-tauri/deny.toml`. CI runs both on every push.

To report a vulnerability, see [SECURITY.md](../SECURITY.md).
