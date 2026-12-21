# Testing

The test catalog from the engineering guides, mapped to this repository.

| Test type | Status | Where |
|---|---|---|
| Static analysis, formatting | done | `cargo fmt --check`, `cargo clippy -D warnings`, Biome |
| Unit tests | done | `src/**` modules: policy, flags, sources, store, auth, config |
| Integration tests (HTTP + DB) | done | `tests/e2e_v1.rs`, `tests/e2e_admin.rs`, `tests/security_matrix.rs` |
| End-to-end (API) | done | real Axum router, SQLite, SSE, WebSocket, MCP HTTP, federation |
| Protocol matrix | done | `protocols::allowed` unit tests; consumer/source restrictions and WS subprotocol auth in `tests/e2e_admin.rs` |
| WebSocket stream | done | `EventFilter`/client-message unit tests; live upgrade, ping/pong and subscribe E2E |
| End-to-end (consumer client) | done | `src/bin/vaultbird.rs` against a real server + fake Vaultwarden |
| End-to-end (CLI black box) | done | `tests/cli_e2e.rs` spawns the compiled binary |
| MCP stdio E2E | done | `tests/cli_e2e.rs::mcp_stdio_speaks_json_rpc` |
| Migration and persistence | done | `store::tests::migrations_are_idempotent_and_preserve_data` |
| Concurrency / races | done | `store::tests::concurrent_writes_are_serialized` |
| Security / authz bypass matrix | done | `tests/security_matrix.rs` |
| Log and audit redaction | done | `SecretValue` unit test, audit assertion in `e2e_v1`, poller fingerprint test |
| Fault injection | done | Vaultwarden 401/500 mapping, source degradation, token expiry/revocation |
| Webhook delivery | done | signed payload + filtering against a fake receiver (`server::webhook`) |
| Retention pruning | done | global + per-source/event rules (`server::retention`) |
| Property-style tests | done | path-prefix boundary loop, flag rollout distribution |
| Contract / schema fixtures | done | JSON Schema in `schemas/`, `aquifer schema validate`, typed manifest specs |
| Hot reload (cross-process) | done | `resource_events` tail test; Vaultbird SSE test |
| WebUI unit/component tests | done | `web/src/lib/*.test.*` (Vitest) |
| Accessibility (axe) | gap | Biome a11y lint only; browser axe is planned with Playwright |
| Web E2E (real browser) | gap | Playwright planned |
| Visual regression | gap | planned |
| Load / stress / memory | gap | no k6 or criterion suite yet |
| Chaos (network partitions, kill -9) | partial | source failure and SSE reconnect paths; no chaos harness |
| Mutation testing | gap | not configured |
| Cross-platform | partial | Linux locally; macOS CI job; Windows untested |
| i18n / RTL | gap | English only |
| PWA / offline | gap | not applicable yet |
| Smoke / canary | done | `/healthz`, `/readyz`, `/version` and the release checklist |

Run everything with `mise run check`; coverage with `mise run coverage`.
