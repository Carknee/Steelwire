# Development

## Prerequisites (Windows)

| Tool | Version used | Install |
| --- | --- | --- |
| Node.js | 24 LTS (20.19+ / 22.12+ required by Vite 8) | `winget install OpenJS.NodeJS.LTS` |
| Rust | 1.90 or newer (Tauri's minimum; 1.99.1 at time of writing), MSVC toolchain | `winget install Rustlang.Rustup` |
| Visual Studio 2022 Build Tools | 17.14, *Desktop development with C++* | `winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"` |
| WebView2 runtime | preinstalled on Windows 11 | — |

Open a new terminal after installing so `PATH` is refreshed.

## Everyday commands

Run these from the repository root (the folder with `package.json`). In Windows PowerShell 5.1, type `npm.cmd` instead of `npm` (its default execution policy blocks `npm.ps1`, and `&&` doesn't exist there, so run one command per line). In Command Prompt, Git Bash or PowerShell 7, plain `npm` works.

```powershell
npm.cmd install
npm.cmd run tauri dev        # desktop app + Vite hot reload
npm.cmd run dev              # UI only in a normal browser, using the labelled sample backend
npm.cmd run typecheck
npm.cmd test
npm.cmd run test:rust        # cargo test for src-tauri
cargo test --manifest-path src-tauri/Cargo.toml live_ -- --ignored --nocapture    # hits real feeds, KEV, NVD and EPSS
npm.cmd run tauri build      # Windows installer (NSIS) under src-tauri/target/release/bundle
npm.cmd run gen:brand        # regenerate the brand SVGs, favicon and every icon size from src/brand/mark.mjs
```

### Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request: frontend typecheck, tests and build; `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` and a release desktop build (no installer) on Windows; and `cargo deny` plus `npm audit` for dependency policy. Run the same locally before committing:

```powershell
npm.cmd run typecheck
npm.cmd test
npx.cmd vite build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm.cmd run test:rust
```

### Tests

- Rust: unit tests next to the code, against an in-memory database. Migrations are tested from older schema versions (including a v5 database with case data, the v6 backup rule, the v7 history backfill and the v8 topic remap). Local-AI cancellation and the time limit are tested against a stand-in Ollama server that reports when the connection is dropped.
- Frontend: pure-logic tests (`tests/*.test.ts`) and component tests (`tests/components.test.tsx`) that render real components to HTML with `react-dom/server`, so no browser or extra test library is needed.

### Testing against a copy of real data

Never point a development build at the live database. To try a build against real data, copy it first and use the two test-only environment variables:

```powershell
$t = "$env:TEMP\steelwire-copy"; New-Item -ItemType Directory -Force $t | Out-Null
Copy-Item "$env:APPDATA\io.github.carknee.steelwire\steelwire.db" "$t\steelwire.db"   # close Steelwire first, or use the VACUUM INTO helper below
$env:STEELWIRE_DATA_DIR = $t                         # where the app keeps steelwire.db (normally unset)
$env:WEBVIEW2_USER_DATA_FOLDER = "$t\webview"    # a separate browser profile (motion and other UI preferences)
& "src-tauri\target\release\steelwire.exe"
```

`cargo test upgrade_a_copy -- --ignored --nocapture` (with `STEELWIRE_DB` set) makes a consistent copy with `VACUUM INTO` and upgrades only the copy.

### Windows long-path note

Cargo's nested build directories can exceed Windows' 260-character path limit when the project lives in a deeply nested folder (the symptom is `LNK1104: cannot open file ...build_script_build-*.exe`). Either keep the repo in a short path such as `C:\dev\steelwire`, or set a short target directory for your shell:

```powershell
$env:CARGO_TARGET_DIR = "C:\t\steelwire"
```

## Conventions

- Domain logic lives in Rust modules that take `&Connection` and are covered by unit tests using `db::open_memory()`; keep `commands.rs` thin.
- Add schema changes as a new entry in `db.rs::MIGRATIONS`.
- Every external connector must validate input, use `net::fetch` (never a raw `reqwest` call), cap response size, store source + timestamps, and return an explicit `ok / empty / error`.
- Never store source-reported data and Steelwire's own conclusions in the same field.
- Do not add Tauri plugins or capability permissions without documenting why in `docs/security.md`.
- New news sources: add to `news/sources.rs::BUILTIN` only after verifying the feed responds with a parseable feed, and record the finding in `docs/data-sources.md`.

## Dependency licenses

Direct dependencies (all permissive; verify transitive licenses with `cargo install cargo-deny && cargo deny check licenses` and `npx license-checker` before each release):

| Dependency | License |
| --- | --- |
| Tauri 2, tauri-plugin-opener | Apache-2.0 OR MIT |
| React, React DOM | MIT |
| Vite, @vitejs/plugin-react, Vitest | MIT |
| TypeScript | Apache-2.0 |
| rusqlite (bundles SQLite) | MIT (SQLite is public domain) |
| reqwest, tokio, serde, serde_json, url, chrono, regex, thiserror, html-escape, axum, tokio-stream, futures-util | MIT OR Apache-2.0 (html-escape: MIT) |
| feed-rs, uuid | MIT / Apache-2.0 |
| keyring, qrcode | MIT OR Apache-2.0 |
| @fontsource Michroma, Sora, JetBrains Mono Variable | OFL-1.1 (fonts) |
| @resvg/resvg-js (development only: renders the icons in `npm run gen:brand`) | MPL-2.0 |

Fonts are bundled locally (Michroma, Sora and JetBrains Mono, all under the SIL OFL 1.1; licence texts in `docs/LICENSE-font-*.txt`). The app icon and the Globe eye mark are original to this project.

## Auditing

```bash
cargo install cargo-audit cargo-deny --locked
cd src-tauri && cargo audit && cargo deny check   # advisories, licenses, bans, sources (policy in deny.toml)
npm audit
```

Last run 2026-11-12: no known vulnerabilities; license policy passes (permissive licenses plus MPL-2.0; the one LGPL mention is `r-efi`, which is also offered under MIT/Apache-2.0).
