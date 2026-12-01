# Contributing to Steelwire

Thanks for helping. Steelwire is Apache-2.0 licensed; by contributing you agree your contribution is licensed under the same terms.

1. Read [docs/architecture.md](docs/architecture.md) and [docs/security.md](docs/security.md) first — the privacy and evidence rules are product requirements, not style.
2. Set up the environment with [docs/development.md](docs/development.md).
3. Keep changes small and tested: `cargo test` and `npm test` must pass, and `npm run typecheck` must be clean.
4. For a new data source, follow the checklist in `docs/development.md` (verify the endpoint and its terms, validate input, use `net::fetch`, cap sizes, store provenance, return explicit success/empty/error, document what is sent).
5. Do not commit secrets, API keys, real lookup data, or full copyrighted article text.
6. Prefer simple code over new abstractions or dependencies; explain any new dependency (and its license) in the pull request.
