# AGENTS.md: working in Aquifer

Aquifer is a policy-aware delivery plane for secrets and configuration: Rust
(Axum + SQLite) backend, React + TypeScript WebUI, one `/v1` API, CLI and MCP.

## Commands

```bash
mise run web:install   # first time
mise run dev           # server on 0.0.0.0:8766
mise run web:dev       # Vite dev server (proxies /v1)
mise run test          # secrets + Rust + WebUI
mise run e2e           # API end-to-end tests
mise run coverage      # Rust and WebUI coverage gates
mise run lint          # fmt check + clippy + Biome
mise run build         # WebUI + release binary
mise run check         # everything
```

## Layout

- `src/domain/` manifests and typed specs. No I/O.
- `src/store/` SQLite, migrations, repositories, audit hash chain.
- `src/policy/` pure decision engine plus a store-backed wrapper.
- `src/flags/` pure flag evaluation and deterministic bucketing.
- `src/sources/` `SourceAdapter` trait and adapters (`env`, `vaultwarden`, `aquifer`).
- `src/server/` Axum routes, auth middleware, SSE hub, source poller.
- `src/cli/` clap commands over the same services.
- `src/mcp/` MCP tools over stdio and HTTP.
- `web/` React 19 + Vite + TanStack Router/Query + Tailwind.

## Rules

1. **The API is the product.** The WebUI and CLI use the same services; never put policy or business logic in a handler or a component.
2. **Never log, store or event secret values.** Use `SecretValue`, return values only from explicit read endpoints, and keep SSE payloads to paths and versions.
3. **Policy fails closed.** Default deny, explicit deny wins. Every new data path must call the same decision function.
4. **Small files and clear layers.** Domain logic in `aquifer-core`-style modules with no HTTP or SQL, handlers only parse/call/format.
5. **No hardcoded constants.** Ports, TTLs, limits, paths and timeouts come from `aquifer.toml` or env.
6. **Versioned API.** `/v1/...`, RFC 9457 problem+json errors, cursor pagination, `Idempotency-Key` where it matters.
7. **Migrations are incremental and idempotent.** Never drop user data.
8. **Tests before commit.** Unit + integration + E2E, >= 80% coverage on Rust and WebUI logic.
9. **No real personal data or secrets in the repo.** Use `Alice`, `acct_a`, `5511999990000` in fixtures.
10. **Conventional Commits** (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`).

API docs live in `docs/openapi.json` and are served at `/openapi.json` and
`/docs`; keep them in sync with the router (a test fails when a path is missing).

## Security guardrails

- Admin-only actions call `require_admin`; writes call `require_manage`.
- Tokens are stored as SHA-256 hashes with prefix + last4 only.
- `aquifer run` passes argv directly; never build a shell string.
- Redact before logging; `SecretValue`'s `Debug` is already redacted.
- Source and peer endpoints are admin-configured; keep SSRF in mind when adding defaults.
- The WebUI token lives in memory only (no localStorage/sessionStorage).
