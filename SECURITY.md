# Security policy

Steelwire is early-stage software. Please report suspected vulnerabilities **privately** rather than in a public issue — use GitHub's private vulnerability reporting for this repository (Security → Report a vulnerability) once the repository is published, and include reproduction steps and affected version.

Areas of particular interest: the outbound-request guard (`src-tauri/src/net.rs`), parsing of feeds and lookup responses, the Tauri capability configuration, the local web interface (`src-tauri/src/web/`), and anything that could cause Steelwire to open or execute collected content.

See [docs/security.md](docs/security.md) for the security model and known limitations.
