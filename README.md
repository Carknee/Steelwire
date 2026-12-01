<p align="center">
  <img src="docs/images/banner.png" alt="Steelwire" width="480">
</p>

<p align="center">
  <b>A free, open-source, privacy-focused Windows application that brings cybersecurity news and CVE lookups together in one place.</b><br>
  No accounts. No telemetry. No cloud AI. Your data stays local, and information is traceable to its original sources.
</p>

<p align="center">
  <a href="https://github.com/Carknee/Steelwire/releases/latest"><b>Download</b></a> ·
  <a href="#workspaces">Features</a> ·
  <a href="#on-your-phone">Phone</a> ·
  <a href="#installation--development">Build from Source</a> ·
  <a href="#documentation">Documentation</a>
</p>

<p align="center">
  <img src="docs/images/news.png" alt="Steelwire News: cybersecurity headlines and today's AI briefing" width="900">
</p>

## Workspaces

Steelwire combines three workspaces for browsing cybersecurity news, researching vulnerabilities, and managing the application.

### News

Keep up with cybersecurity news from multiple sources in one place.

* 19 verified feeds across six topics, with support for custom feeds.
* Search, filter, and save articles.
* Identify exploitation-related headlines and vulnerabilities listed in CISA KEV.
* Automatic updates, duplicate detection, and Quick Read summaries.
* Follow products and vendors to find relevant cybersecurity news.

<p align="center">
  <img src="docs/images/relevant-to-me.png" alt="Relevant to Me: headlines related to tracked products and vendors" width="900">
</p>

### CVE Lookup

Look up vulnerabilities by CVE ID or product name. Steelwire brings together vulnerability information from multiple sources, including:

* Severity and CVSS scores.
* Confirmed exploitation status.
* EPSS exploitation likelihood.
* Known ransomware use.
* Affected products and recommended actions.
* Vulnerability timelines and related news.
* Original source records.

Vulnerabilities affecting products on your Relevant to Me list are also identified.

<p align="center">
  <img src="docs/images/cve-lookup.png" alt="CVE Lookup: Log4Shell vulnerability details" width="900">
</p>

### Settings

Manage news feeds, CVE sources, local AI, remote access, and data retention. You can also configure an optional NVD API key and manage locally stored data.

<p align="center">
  <img src="docs/images/settings.png" alt="Settings: application configuration and news feeds" width="900">
</p>

## On Your Phone

Access Steelwire from your phone or another device through its browser interface. Browse cybersecurity news, search CVEs, and add Steelwire to your phone's Home Screen for easier access. A tab bar at the bottom of the screen switches between News, CVE Lookup, and Settings.

<p align="center">
  <img src="docs/images/phone-news.png" alt="Steelwire News on a phone" width="300">
  &nbsp;&nbsp;
  <img src="docs/images/phone-cve.png" alt="CVE Lookup on a phone" width="300">
</p>

See [Remote Access](#remote-access) for setup instructions.

## CVE Sources

Steelwire uses three free public sources for vulnerability information:

* CISA Known Exploited Vulnerabilities (KEV).
* NIST National Vulnerability Database (NVD).
* FIRST Exploit Prediction Scoring System (EPSS).

CISA KEV matching happens locally. During a CVE lookup, only the CVE ID is sent to the relevant external source.

See [Data Sources](docs/data-sources.md) for more information.

## Local AI

Steelwire optionally supports local AI through [Ollama](https://ollama.com/). A locally running model (4–8B recommended) can generate:

* **Today's Briefing:** A summary of important cybersecurity news with links to the original articles.
* **Relevant to Me:** Identifies news related to tracked products and vendors, including matches that keyword searches might miss.

AI-generated content is labeled and linked to its original sources. AI does not modify CVE lookup results or determine vulnerability facts.

All AI processing happens locally. No information is sent to a cloud AI service.

To set it up, install Ollama (`winget install Ollama.Ollama`), then open **Settings → Local AI** and download **qwen3:4b** (2.5 GB, faster) or **qwen3:8b** (5.2 GB, better answers) with one click. Ollama downloads the model once; after that it works offline.

<p align="center">
  <img src="docs/images/settings-ai.png" alt="Local AI settings" width="900">
</p>

## Download

Download the latest installer from [GitHub Releases](https://github.com/Carknee/Steelwire/releases/latest) and run it.

Steelwire installs for your Windows account only, requires no administrator privileges, and starts with default settings.

Installing a new version over an older one keeps your data.

> **Note:** Windows may display a "Windows protected your PC" warning because the installer is not code-signed. Select **More info**, then **Run anyway**.

## Installation & Development

### Requirements

* Node.js 20.19+ or 22.12+ (`winget install OpenJS.NodeJS.LTS`)
* Rust stable MSVC (`winget install Rustlang.Rustup`)
* Visual Studio 2022 Build Tools with Desktop development with C++ (see [Development](docs/development.md))
* WebView2 (included with Windows 11)

Open a new terminal after installing them.

### Commands

Run these in Windows PowerShell from the Steelwire folder (the one with `package.json`). They use `npm.cmd` because Windows PowerShell's default policy blocks the `npm` script; in Command Prompt or PowerShell 7, plain `npm` works too.

```powershell
npm.cmd install
npm.cmd run tauri dev
npm.cmd run tauri build
npm.cmd test
npm.cmd run test:rust
```

Steelwire is built with [Tauri 2](https://tauri.app/), Rust, React, and TypeScript. Application data is stored in SQLite.

See [Development](docs/development.md) for setup instructions.

## Remote Access

Steelwire includes a browser interface for accessing the application outside the desktop window.

Enable Settings → Remote Access to generate a private access link, or run `steelwire.exe --web` to launch the web interface without opening the desktop application.

For access from other devices, Steelwire supports [Tailscale](https://tailscale.com/). Tailscale connects your own devices through a private network without exposing Steelwire to the public internet.

To open it on your phone, press **Show QR Code** next to the remote link and point the phone's camera at it, then add the page to your Home Screen.

Remote sessions are read-only, and the web server binds to `127.0.0.1`.

See [Security](docs/security.md) for more information.

## Privacy

Steelwire is designed to keep your data local and minimize external communication.

* No accounts or telemetry.
* News is retrieved from your enabled feeds.
* CVE lookups retrieve information from public vulnerability sources.
* Local AI runs through Ollama without relying on cloud AI services.
* Links are never opened automatically.
* Information sent during external lookups is disclosed to the user.

Application data is stored locally in a single SQLite file, `steelwire.db`, in Steelwire's folder under `%APPDATA%` (your Windows user profile). Settings → Privacy & Data shows its exact location.

Optional credentials, including the NVD API key and remote access secret, are stored in Windows Credential Manager.

## Documentation

[Design](docs/design.md) · [Architecture](docs/architecture.md) · [Data Sources](docs/data-sources.md) · [Security](docs/security.md) · [Development](docs/development.md) · [Contributing](CONTRIBUTING.md) · [Security Policy](SECURITY.md)

## License

Copyright 2026 Carknee. Steelwire is licensed under [Apache-2.0](LICENSE); see [NOTICE](NOTICE).
