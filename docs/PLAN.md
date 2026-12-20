# Aquifer implementation plan

**Status:** draft for review
**Date:** 2026-12-20
**Related:** [research-landscape.md](research-landscape.md), [README.md](../README.md)

## Status (2026-12-20)

| Area | State |
|---|---|
| Server `/v1`, auth, tokens, audit | done |
| Manifests: apply/plan/export/validate/prune | done |
| Policy: grants + typed conditions, deny-overrides | done (Cedar tier deferred, ADR 0002) |
| Flags: rules + deterministic rollout | done |
| Sources: `env`, `vaultwarden` (http/command), `aquifer` | done |
| SSE: replay, policy filtering, prefix/kinds filters | done |
| Federation: peer bearer token, path delegation, hop limit, trace | done (mTLS/token exchange deferred, ADR 0003) |
| MCP: stdio + HTTP, reads + proposals | done |
| CLI + WebUI | done |
| Rust unit/integration/E2E + WebUI unit tests | done |
| OIDC/SSO, OpenAPI/Swagger, Playwright E2E, screenshots/GIF, jscpd | not yet |
| Postgres, source push mode, encrypted cache, approval UI | not yet |
| Single crate instead of the planned workspace | ADR 0001 |



---

## 1. Goal and v1 scope

Aquifer is a policy-aware delivery plane for secrets and configuration. It reads from sources that already hold the truth (`.env`, Vaultwarden, OpenBao later), decides per consumer, and pushes changes to humans, services and agents over one API.

**V1 must do all of this end to end:**

- **Web UI and CLI** over the same `/v1` API. Neither is privileged; everything in the UI is expressible as code.
- **Sources:** `env` (process env + `.env` files) and `vaultwarden` (Bitwarden-compatible API).
- **Hot reload over SSE:** consumers subscribe, receive an invalidation event, and re-read.
- **Flags:** boolean/string/number/JSON flags with targeting and percentage rollout.
- **Policy language:** grants (RBAC/relationships) + Aquifer policy documents + Cedar escape hatch.
- **Federation:** one Aquifer instance can be a source for another, with path delegation and audit.
- **Everything as code:** every resource is a YAML/JSON manifest applied with `aquifer apply`; server settings live in `aquifer.toml`.

**Explicit non-goals for v1:** password-manager UI, mobile app, secret storage engine, PKI, PAM, full experimentation statistics, gRPC, multi-region HA, Postgres.

---

## 2. Principles

1. **The API is the product.** Web, CLI and MCP are clients of `/v1`. No feature exists only in the UI.
2. **Source-neutral.** Aquifer is a broker first; storing values is an optional mode, not the architecture.
3. **Policy before data.** Every read, write, watch and federation hop passes the same decision point. Default deny, explicit deny wins.
4. **Never leak values into logs, events or errors.** SSE carries paths and versions, not secrets. `SecretString` with redacted `Debug` and zeroize on drop.
5. **Fail closed, but fail useful.** A source being down must not silently widen access; it may serve a stale, still-authorized cached value with an explicit `stale` marker.
6. **Standards over invention.** OpenAPI, RFC 9457 errors, SSE, OpenFeature for flags, AuthZEN-shaped policy checks, MCP for agents, Cedar for the advanced policy tier.
7. **Small files, clear layers.** Hexagonal: domain in `aquifer-core`, I/O in `aquifer-store`/`aquifer-sources`, transport in `aquifer-server`/`aquifer-cli`.
8. **Everything configurable.** Ports, timeouts, TTLs, page sizes, limits, paths and feature toggles come from `aquifer.toml` or env with documented defaults.

---

## 3. Stack decisions

| # | Decision | Recommendation | Why |
|---|---|---|---|
| D1 | Backend language | **Rust 2024**, Axum 0.8, Tokio | Matches `mymessages`; single binary; strong typing for a security product |
| D2 | Web stack | **React 19 + TypeScript + Vite 8 + TanStack Router/Query + Tailwind v4** | Matches the user's existing WebUI conventions |
| D3 | Lint/format | **rustfmt + clippy**, **Biome**, **jscpd**, **actionlint** | Same gates as `mymessages` |
| D4 | Local storage | **SQLite** via `rusqlite` (bundled), versioned migrations | Local-first, backup-friendly, proven in `mymessages` |
| D5 | Secret values at rest | **Metadata only; values fetched on demand and cached in memory** (optional encrypted cache later) | Minimizes blast radius; sources stay the source of truth |
| D6 | Server config | **TOML** (`aquifer.toml`) + env overrides | Same model as `mymessages` |
| D7 | Resource config | **YAML manifests** (JSON accepted) under `aquifer/`, applied with `aquifer apply` | GitOps, reviewable, UI parity |
| D8 | Policy engine | **Cedar crate** embedded, with a thin Aquifer policy document that compiles to Cedar | Real language, formally analyzable, no parser to maintain |
| D9 | Identity | Local admin + **PATs** + **OIDC**; **mTLS** for workloads; agent tokens | Covers human, service and agent |
| D10 | Flags | Own model + **OpenFeature** provider | Standard SDK surface, simple backend |
| D11 | Federation transport | **HTTPS + mTLS + RFC 8693 token exchange + signed bundles** | Strong machine trust, attenuated delegation |
| D12 | MCP | **stdio** (`aquifer mcp`) + **Streamable HTTP** (`/v1/mcp`) | Works for local agents and remote ones |
| D13 | License | **Apache-2.0** (recommended, to be confirmed) | Adoption; avoids the Vault/Redis trap |
| D14 | Docs | `PLAN.md`, `ARCHITECTURE.md`, `POLICY.md`, `PROTOCOL.md`, `SECURITY.md`, ADRs | Plan now, details as decisions land |

---

## 4. Architecture

```
aquifer/
├── crates/
│   ├── aquifer-core/       # domain types, policy compiler, flag evaluator, errors
│   ├── aquifer-protocol/   # API DTOs, OpenAPI, SSE event types, manifest schemas
│   ├── aquifer-store/      # SQLite, migrations, repositories, audit hash chain
│   ├── aquifer-sources/    # SourceAdapter trait + env + vaultwarden (+ openbao later)
│   ├── aquifer-server/     # Axum routes, auth, SSE hub, federation, MCP HTTP
│   ├── aquifer-cli/        # `aquifer` binary: serve, apply, get, run, policy, ...
│   └── aquifer-mcp/        # MCP tool definitions (stdio + shared with server)
├── web/                    # React + TS + Vite + TanStack + Tailwind
├── docs/                   # this plan + architecture + ADRs
├── aquifer/                # example manifests (no secrets)
├── tests/                  # Rust E2E, fixtures, perf
├── scripts/                # screenshots, demo GIF, e2e browser
├── aquifer.toml            # server config (committed defaults)
├── .env.example            # every supported env var (no values)
├── .mise.toml              # pinned tools + tasks
├── AGENTS.md               # conventions for AI agents
├── RELEASE.md              # release and rollback procedure
└── Dockerfile              # multi-stage, non-root (UID 10001)
```

**Runtime shape:** one `aquifer` binary serves the API, the embedded WebUI, the SSE hub, the MCP endpoint and the federation endpoint. `aquifer` also runs one-shot CLI commands against either a local database or a remote server.

**Layering rule:** `aquifer-core` has no HTTP, SQL or filesystem. `aquifer-server` handlers only parse, call a service, and format. That keeps the policy and flag logic testable without a server.

---

## 5. Domain model (resources as code)

Every resource is a manifest with `apiVersion`, `kind`, `metadata` and `spec`.

| Kind | Purpose | Key fields |
|---|---|---|
| `Namespace` | Tenant/environment boundary | `name`, `description` |
| `Source` | Where values come from | `type` (`env`, `vaultwarden`, `openbao`), `config_ref`, `prefix`, `poll_interval` |
| `Consumer` | Human, service or agent identity | `kind`, `namespace`, `roles`, `attributes`, `disabled` |
| `Role` | Named permission set | `grants` |
| `Grant` | RBAC/relationship tuple | `consumer`/`group`, `role`, `resource` (path prefix), `actions` |
| `Policy` | Conditional rules | `effect`, `principal`, `action`, `resource`, `conditions`, `cedar` |
| `Item` | A named config/secret reference | `path`, `source`, `source_key`, `sensitive`, `default`, `ttl` |
| `Flag` | Feature flag | `type`, `default`, `variants`, `rules`, `rollout` |
| `FederationPeer` | Another Aquifer | `endpoint`, `trust`, `direction`, `paths`, `ttl` |
| `Token` | PAT/agent token metadata | `consumer`, `scopes`, `expires_at`, `last4` (never the hash in output) |
| `Webhook` | Outbound notification (later) | `url`, `events`, `secret_ref` |

**Canonical ID:** `<namespace>/<kind>/<name>` (for example `prod/Consumer/billing-api`). Paths for items are hierarchical strings (`apps/billing/db/password`) with prefix matching.

**Example manifest set:**

```yaml
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: Source
metadata: { name: homelab-env }
spec:
  type: env
  files: [".env", "apps/*/.env"]
  poll_interval: 30s
---
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: Source
metadata: { name: homelab-vw }
spec:
  type: vaultwarden
  endpoint: https://vault.home.arpa
  credential_ref: env:VW_CREDENTIALS   # never the value itself
---
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: Consumer
metadata: { name: billing-api }
spec:
  kind: service
  namespace: prod
  attributes:
    region: us-east-1
    workload: "spiffe://home.arpa/billing-api"
---
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: Grant
metadata: { name: billing-read }
spec:
  consumer: billing-api
  resource: "apps/billing/*"
  actions: [read, watch]
---
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: Policy
metadata: { name: billing-prod-only }
spec:
  effect: permit
  principal: { consumers: [billing-api] }
  action: [read]
  resource: { path: "apps/billing/*" }
  conditions:
    - source_ip in ["10.0.0.0/8", "fd00::/8"]
    - time_window: "08:00-20:00 America/Sao_Paulo"
  require: { mfa: false }
---
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: Flag
metadata: { name: new-billing-ui }
spec:
  namespace: prod
  type: boolean
  default: false
  rules:
    - when: { consumer_kind: service, attributes: { region: us-east-1 } }
      value: true
  rollout: { percentage: 25, bucket_by: consumer.id, salt: v1 }
---
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: FederationPeer
metadata: { name: edge }
spec:
  endpoint: https://edge.home.arpa:8443
  direction: pull
  trust: { mode: mtls, ca_ref: env:EDGE_CA }
  paths: ["edge/*"]
  ttl: 60s
```

**Apply semantics:**

- `aquifer plan -f aquifer/` shows create/update/delete diffs.
- `aquifer apply -f aquifer/` is server-side apply with field ownership and optimistic concurrency (`metadata.revision` / `If-Match`).
- `aquifer export -f aquifer/` round-trips the desired state.
- `--prune` deletes resources that disappeared from the files.
- `--dry-run=server` validates against the real server.
- Inline secret-looking values are rejected unless `--allow-inline-secret` is passed with a loud warning; `valueFrom`/`source` references are the norm.
- Every apply is audited with the actor, file hash and diff summary.

---

## 6. Policy model

Three tiers, one decision point:

1. **Grants (RBAC + relationships).** `Grant(consumer, role, resource-prefix, actions)`. Covers the common case: "billing-api may read `apps/billing/*`". Roles expand into grants. Groups are relationships (`group:devs#member@consumer:alice`).
2. **Aquifer Policy documents.** Declarative conditions on top of grants: IP/CIDR, time window, consumer attributes, source, sensitivity, approval requirement, agent flag. Compiled into Cedar.
3. **Cedar source.** Full escape hatch for anything the first two tiers cannot express. Stored on the `Policy` as `cedar:` and reviewed like code.

**Decision algorithm:** explicit `deny` > `permit` > default deny. A read also requires the resource to exist and the source to be healthy (or an explicitly authorized stale cache). Every decision returns `{decision, reason, matched_policies[], obligations[]}`.

**Input schema (stable contract):**

```json
{
  "principal": { "id": "prod/Consumer/billing-api", "kind": "service", "namespace": "prod",
                 "attributes": { "region": "us-east-1" }, "roles": ["reader"] },
  "action": "read",
  "resource": { "path": "apps/billing/db/password", "source": "vaultwarden",
                "sensitive": true, "namespace": "prod" },
  "context": { "source_ip": "10.1.2.3", "time": "2026-12-20T18:00:00Z",
               "request_id": "req_...", "mfa": false, "via": "cli" }
}
```

**Tooling:** `aquifer policy check --input request.json`, `aquifer policy test --case cases.yaml`, `aquifer policy explain` (prints compiled Cedar + matched rules + obligations). Policy unit tests run in CI like code.

**Why Cedar:** it is a real language with a Rust crate, entity/context modeling, and formal analysis. We do not write a parser in v1. If the Aquifer document layer becomes limiting, the Cedar layer is still there. The reverse (Cedar first, DSL later) is not possible.

---

## 7. Sources

```rust
#[async_trait]
pub trait SourceAdapter: Send + Sync {
    fn kind(&self) -> &'static str;
    async fn probe(&self) -> SourceHealth;
    async fn list(&self, prefix: &str) -> Result<Vec<SourceEntry>, SourceError>;
    async fn read(&self, key: &str) -> Result<SecretValue, SourceError>;
    async fn watch(&self, tx: ChangeSender) -> Result<WatchHandle, SourceError>; // optional
}
```

- **`env` adapter (first):** reads process env and `.env` files (glob), tracks file mtime/hash, emits changes on poll. Keys are normalized (`APP_DB_PASSWORD` → `apps/app/db/password` via a configurable mapping). Never logs values.
- **`vaultwarden` adapter (second):** Bitwarden-compatible API. Credential from `credential_ref` (env/file/keyring). List items/folders, map fields to paths, cache with ETag/updated timestamp, poll. Rate limits and 2FA errors are surfaced as source health, not crashes. This is the riskiest adapter, so it is isolated behind the trait and tested against a fake HTTP server.
- **Later:** OpenBao/Vault, SOPS, 1Password, `.env` from stdin, another Aquifer (federation).
- **OpenBao/Vault adapter notes (decided 2026-12-20):**
  - OpenBao is a **Go** service (a community fork of HashiCorp Vault). We integrate it as an external HTTP source; we never embed it or reimplement it in Rust. Its Go implementation is a deployment/ecosystem advantage for the server, not a constraint on clients.
  - The wire protocol is **HTTP + JSON** under `/v1/...`, so any language can speak it. For Aquifer we need: health, token lookup, KV v2 read/list, and one login method (token, AppRole, Kubernetes or OIDC).
  - Change detection: poll KV v2 metadata (`version`, `updated_time`) until OpenBao's event API is verified for our use.
  - Rust clients: **`vaultrs`** (async, MIT, rustls by default, v0.8.0 as of 2026) is the main crate; `vault_client` is unmaintained (last release 2018). **Recommendation:** start with a thin typed `reqwest` client for the few endpoints we need, using `vaultrs` as a reference; adopt `vaultrs` if our surface grows.
  - There is no mature OpenBao/Vault *server* in Rust. For file-level encryption the Rust ecosystem has `rage` (age) and `rops` (SOPS-like, MPL-2.0); those are useful for the SOPS adapter, not as a Vault replacement.
- **Caching:** in-memory TTL cache keyed by `(source, key, version)`; `stale_ok` only when policy allows and the audit records `stale=true`.
- **Health:** `healthy | degraded | unauthenticated | unreachable`, exposed in the UI and `/v1/sources/:id/health`.

---

## 8. Delivery and SSE

**Endpoint:** `GET /v1/events` with `Authorization`, `Accept: text/event-stream`, optional `?prefix=` and `?kinds=`.

**Event envelope:**

```
event: item.changed
id: 42
data: {"path":"apps/billing/db/password","version":7,"source":"vaultwarden","namespace":"prod","at":"2026-12-20T18:00:00Z"}
```

**Event types:** `hello`, `item.changed`, `item.deleted`, `flag.changed`, `policy.changed`, `source.health`, `federation.peer.changed`, `resync`, `heartbeat`.

**Rules:**

- Events never contain values, only paths, versions and metadata.
- The subscriber's token is authorized for each event; unauthorized paths are silently filtered (with a counter metric).
- `Last-Event-ID` replays from a bounded ring buffer (default 10k events / 5 minutes, configurable). An expired ID gets `resync`, and the client re-reads its bundle.
- Heartbeat every 15s; `X-Accel-Buffering: no`; no proxy buffering.
- Backpressure: per-subscriber bounded channel; on overflow, drop and send `resync`.
- Metrics: active subscribers, events sent, filtered, dropped, replays.
- The WebUI uses the same stream through TanStack Query invalidation.

---

## 9. Flags

- **Types:** boolean, string, number, JSON.
- **Model:** `default`, `variants`, ordered `rules` (attribute matches), `rollout` (percentage, stable bucket, salt).
- **Evaluation:** `POST /v1/flags/evaluate` with `{flag, context}`; deterministic bucket `hash(salt + bucket_by) % 10000 < percentage * 100`. Same context always gets the same variant.
- **Context:** consumer id, kind, namespace, attributes, region, IP, time. Never secrets.
- **OpenFeature provider:** Rust and TypeScript providers map to the same evaluation API.
- **SSE:** `flag.changed` invalidates client caches.
- **UI:** list, targeting editor, rollout slider, evaluation simulator (show why a context got a variant).
- **Guardrail:** flags are config, not secrets. A flag value may reference a secret path but never carry the value.

---

## 10. Federation

**Goal:** instance A can consume from instance B as just another source, with attenuated identity and a full audit chain.

**Protocol sketch (`docs/PROTOCOL.md` will own the final version):**

1. **Discovery:** `GET /.well-known/aquifer.json` → `{version, instance_id, public_key, federation_api, auth: ["mtls","oidc"]}`.
2. **Trust:** `FederationPeer.trust` is `mtls` (client cert signed by a CA the peer knows) or `oidc` (issuer + audience). Private keys stay outside manifests (`*_ref`).
3. **Token exchange:** RFC 8693 at `POST /v1/federation/token` with the consumer's subject, target audience, allowed path prefixes and a short TTL. The response is an attenuated JWT with `act` (who the peer is acting for) and `aquifer_paths`.
4. **Read:** `POST /v1/federation/read` with `{paths}` → values + versions + expiry, only for paths the delegated subject may read at the peer. `GET /v1/federation/bundle` returns metadata and non-sensitive config for caching.
5. **Invalidation:** peer SSE (`/v1/federation/events`) or polling with ETag; bundles carry `version` and `expires_at`.
6. **Anti-loop:** `origin_instance`, `hop` (max 2 by default), and path ownership (`edge/*` belongs to the edge peer). No transitive federation by default.
7. **Audit:** `trace_id` plus `federation_chain[]` is propagated and stored on both sides. A read at A that resolves at B appears once in the UI as a chain.
8. **Revocation:** short TTL, version bump, peer disable, and CA/token revocation. A disabled peer fails closed; cached values are only served if policy explicitly allows stale.

Federation is Phase 5; the protocol types and a fake peer test harness are built in Phase 1 so the data model does not need to change later.

---

## 11. API surface (`/v1`)

| Group | Endpoints |
|---|---|
| Auth | `POST /v1/auth/login`, `POST /v1/auth/token`, `GET /v1/auth/whoami`, OIDC `GET /v1/auth/oidc/start`, `GET /v1/auth/oidc/callback`, `POST /v1/auth/logout` |
| Resources | `GET/POST /v1/{namespaces,sources,consumers,roles,grants,policies,items,flags,federation/peers}` and `GET/PATCH/DELETE /v1/.../{name}` |
| Declarative | `POST /v1/apply`, `POST /v1/plan`, `GET /v1/export`, `POST /v1/validate` |
| Data plane | `POST /v1/read` (batch), `GET /v1/bundle` (per consumer), `POST /v1/flags/evaluate`, `POST /v1/policy/check`, `POST /v1/policy/test`, `POST /v1/policy/explain` |
| Streams | `GET /v1/events` (SSE), `GET /v1/watch` (long-poll fallback) |
| Sources | `GET /v1/sources/{name}/health`, `POST /v1/sources/{name}/test`, `POST /v1/sources/{name}/sync` |
| Audit | `GET /v1/audit`, `GET /v1/audit/{id}`, `GET /v1/audit/export` |
| Federation | `GET /v1/federation/peers`, `POST /v1/federation/token`, `POST /v1/federation/read`, `GET /v1/federation/events` |
| Ops | `GET /healthz`, `GET /readyz`, `GET /metrics`, `GET /version`, `GET /openapi.json`, `GET /docs` |
| MCP | `POST /v1/mcp` (Streamable HTTP), `aquifer mcp` (stdio) |

**Conventions:** cursor pagination (`?limit=&cursor=`), `Idempotency-Key` on writes, `If-Match` on updates, RFC 9457 `application/problem+json` errors with stable codes, UTC timestamps, OpenAPI 3.1 generated by `utoipa`.

---

## 12. CLI surface

```
aquifer init [--dir .]
aquifer serve [--config aquifer.toml]
aquifer apply -f aquifer/ [--prune] [--dry-run=server] [--yes]
aquifer plan -f aquifer/
aquifer export -f aquifer/ [--prune]
aquifer validate -f aquifer/
aquifer get <kind> [name] [-o table|json|yaml]
aquifer describe <kind> <name>
aquifer delete <kind> <name> [--yes]
aquifer login --server URL
aquifer whoami
aquifer token create --consumer NAME --ttl 24h
aquifer read <path> [--json] [--reason "..."]
aquifer run --consumer NAME -- <command...>     # inject allowed env, then exec
aquifer config get <path> [--source NAME]
aquifer flag get|set|eval <name> [-c context.json]
aquifer policy check|test|explain
aquifer source list|test|sync
aquifer events [--prefix P] [--kinds ...]
aquifer federation peer list|status|add
aquifer mcp
aquifer doctor
aquifer completions bash|zsh|fish
```

**Global flags:** `--config`, `--server`, `-o/--output`, `--json`, `-q/--quiet`, `-v/--verbose`, `--debug`, `--no-color`, `-y/--yes`, `--dry-run`.
**Exit codes:** `0` ok, `1` error, `2` usage, `3` denied, `4` not found, `5` conflict, `6` unavailable.
**Hygiene:** data on stdout, logs on stderr; `aquifer run` passes argv directly (no shell interpolation); secrets are never accepted as flags (use env/stdin); `--json` schemas are stable and documented.

---

## 13. Web UI

**Stack:** React 19, TypeScript, Vite 8, TanStack Router, TanStack Query, Tailwind v4, lucide-react, Biome, Vitest + Testing Library + axe.

**Routes:**

| Route | Content |
|---|---|
| `/login` | Local login, OIDC button, token paste (in-memory only) |
| `/` | Dashboard: source health, recent changes, active consumers, live event ticker |
| `/items` | Tree/table of config and secret paths, filters in URL, masked values, reveal with reason + step-up |
| `/items/*path` | Item detail: source, version, consumers, policy explain, audit trail |
| `/sources` | Adapters, health, test connection, prefix mapping |
| `/consumers` | Identities, roles, grants, tokens (create/revoke, shown once) |
| `/policies` | List + editor + test cases + decision explainer |
| `/flags` | Flags, targeting rules, rollout, evaluation simulator |
| `/federation` | Peers, trust status, delegated paths, recent federated reads |
| `/audit` | Filterable log, detail drawer, export |
| `/settings` | Server info, auth, OIDC, theme, version/commit/build time |

**UX rules:** URL is the source of truth for filters/tabs; dark/light/system with no FOUC; WCAG 2.1 AA; keyboard-first; mobile-first; no secrets in `localStorage`/`sessionStorage`; error boundaries per route; empty/loading/error states for every table; `data-testid` only for tests and stripped in release builds.

**Components:** design tokens, `AppShell`, `DataTable`, `MaskedValue`, `PathTree`, `PolicyEditor`, `DecisionBadge`, `LiveIndicator`, `ConfirmDialog`, `EmptyState`, `ErrorState`, `VersionFooter`.

---

## 14. Storage model (SQLite)

```
schema_migrations
namespaces(id, name, description, created_at)
sources(id, namespace, name, kind, config_json, credential_ref, enabled, created_at, updated_at)
consumers(id, namespace, name, kind, attributes_json, disabled, created_at)
credentials(id, consumer_id, kind, hash, prefix, last4, scopes_json, expires_at, revoked_at)
roles(id, namespace, name)
grants(id, subject, role_id, resource_prefix, actions_json)
groups(id, name)
group_members(group_id, member)
policies(id, namespace, name, revision, document_json, cedar_text, enabled)
items(id, namespace, path, source_id, source_key, sensitive, ttl_seconds, default_json, revision)
flags(id, namespace, name, type, default_json, variants_json, rules_json, rollout_json, enabled, revision)
federation_peers(id, name, endpoint, direction, trust_json, paths_json, ttl_seconds, enabled, revision)
audit_log(id, ts, actor, consumer, action, resource, decision, reason, source, ip, request_id, trace_id, details_json, prev_hash, hash)
settings(key, value_json)
```

**Rules:** no secret values in the database by default; optional `secret_cache` table with envelope encryption (ADR later); immutable audit rows with a hash chain; migrations are incremental and idempotent (never drop user data); WAL mode, busy timeout, foreign keys on.

---

## 15. Security

- **Threat model** (`docs/SECURITY.md`): compromised consumer token, malicious agent, compromised source, SSRF via source endpoints, path traversal, SSE filtering bypass, federation impersonation, replay, log leakage, DB theft, malicious manifest.
- **Controls:** PATs hashed (Argon2id for passwords, SHA-256/BLAKE3 for high-entropy tokens) with prefix + last4 only; token scopes and expiry; per-IP/route rate limits; request size limits; strict CORS; security headers; CSP in the web app; TLS via rustls; trusted-proxy handling; constant-time comparisons; `SecretString` + zeroize; redaction in `tracing`; audit every value read; step-up auth for UI reveal; deny-by-default policy; allowlisted source URLs to prevent SSRF; `path` normalization and prefix checks; federation mTLS + audience + short TTL; no secrets in manifests; `gitleaks` in CI.
- **Bootstrap:** `aquifer init` generates an admin token, prints it once to stderr, stores only its hash.
- **Supply chain:** `cargo-deny`, `npm audit`, Dependabot/Renovate, pinned toolchains, lockfiles committed.

---

## 16. Observability

- `tracing` with JSON in production and pretty in development; MDC fields `request_id`, `trace_id`, `route`, `status`, `duration_ms`, `consumer_id`, `namespace`.
- `/metrics` (Prometheus): RED per route, SSE subscribers/events/drops, source health and latency, policy decisions by effect, cache hit/miss, federation hops.
- `/healthz` (liveness), `/readyz` (DB + critical sources), `/version` (semver, commit, build time, release URL).
- OpenTelemetry optional via `OTEL_EXPORTER_OTLP_ENDPOINT`.
- Debug tools build-gated (`debug-tools` feature), 404 in release.

---

## 17. Testing strategy

| Layer | Rust | Web |
|---|---|---|
| Static | rustfmt, clippy `-D warnings`, jscpd | tsc, Biome, jscpd |
| Unit | core policy compiler, flag bucketing, path normalization, config precedence, `SecretString` redaction | formatters, hooks, services, reducers |
| Integration | Axum `oneshot`, SQLite temp DB, migrations, repository, source adapters against fake HTTP servers | component + route tests with mocked API |
| Contract | OpenAPI snapshot, manifest schema fixtures | API types generated/checked against OpenAPI |
| E2E | spawn server + CLI subprocess: apply → read → SSE event → policy deny → federation fake peer | Playwright: login → browse → reveal → policy test → flag toggle |
| Security | authz bypass matrix, path traversal, SSE filtering, token expiry, federation audience mismatch | axe on every route, CSP check |
| Resilience | source down, stale cache, SSE reconnect, DB busy, rate limit | offline/error/empty states |
| Performance | startup, bundle read, 10k-item list, SSE fanout (k6 optional) | bundle budget, Lighthouse |

**Gates:** ≥80% line coverage in Rust and Web; `mise run check` green; no unexpected `console.error`/warn in browser E2E; no real secrets in fixtures (use `Alice`/`acct_a`/`5511999990000` conventions).

---

## 18. Tooling, CI and release

**`.mise.toml` tasks (mirroring `mymessages`):** `dev`, `web:dev`, `build`, `web:build`, `web:build:debug`, `test`, `test:rust`, `test:web`, `e2e`, `e2e:web`, `coverage`, `lint`, `format`, `format:check`, `dupes`, `a11y`, `secrets`, `screenshot`, `gif`, `check`, `migrate`.

**CI (GitHub Actions):** lint → test + coverage → e2e → web build (assert test IDs stripped, bundle budget) → cargo-deny/npm audit → gitleaks → docker build. Release on tag: multi-arch binaries, checksums, GHCR image, changelog, `vX.Y.Z`.

**Docker:** multi-stage, non-root `appuser:appgroup` UID/GID 10001, minimal runtime image, healthcheck, read-only root where possible.

**Docs required before v1:** `README.md`, `AGENTS.md`, `RELEASE.md`, `docs/ARCHITECTURE.md`, `docs/POLICY.md`, `docs/PROTOCOL.md`, `docs/SECURITY.md`, `docs/ADAPTERS.md`, `docs/MCP.md`, `skills/aquifer/SKILL.md`.

---

## 19. Repo layout and conventions

- Files under ~200–300 lines; split by responsibility.
- Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`).
- No secrets, no real personal data, no machine-specific paths in the repo.
- Default port **8765** (same as `mymessages`) or **8766** if both run together; configurable. *(Decision: use 8766 to avoid a collision; confirm.)*
- `AGENTS.md` will encode the rules from this plan plus the `mymessages` conventions.

---

## 20. Phases and milestones

### Phase 0 - Foundation
- [ ] `cargo` workspace + crates skeleton; `web/` scaffold; `mise` tools/tasks
- [ ] `aquifer.toml`, `.env.example`, config loader with precedence + validation
- [ ] `AGENTS.md`, `README` quickstart, `RELEASE.md`, `docs/ARCHITECTURE.md` skeleton
- [ ] Axum server with `/healthz`, `/readyz`, `/version`, `/metrics`, problem+json errors
- [ ] structured logging + request IDs + graceful shutdown
- [ ] Web shell: router, theme, design tokens, AppShell, version footer, 404/500
- [ ] CI: fmt, clippy, tsc, Biome, tests, coverage gate, gitleaks, jscpd
- **Gate:** `mise run check` green; server starts; UI renders; Docker image runs non-root.

### Phase 1 - Control plane, policy, CLI
- [ ] SQLite schema + migrations + repositories
- [ ] Manifest schemas (`aquifer-protocol`), `validate`, `plan`, `apply`, `export` with revisions
- [ ] Consumers, roles, grants, groups; token create/revoke (hash only)
- [ ] Policy compiler: grant + document → Cedar; `check`, `test`, `explain`
- [ ] Audit log with hash chain + query API
- [ ] CLI skeleton: `init`, `login`, `get`, `describe`, `apply`, `plan`, `token`, `policy`
- [ ] OpenAPI + Swagger UI
- **Gate:** apply a manifest set; permitted read passes; explicit deny wins; audit shows both; CLI E2E covers it.

### Phase 2 - Sources, delivery, SSE
- [ ] `SourceAdapter` trait + contract test suite
- [ ] `env` adapter (process + `.env` glob) with change detection
- [ ] `vaultwarden` adapter against a fake server; credential refs; health states
- [ ] `/v1/read`, `/v1/bundle`, in-memory TTL cache, stale policy
- [ ] SSE hub: filtering, replay, heartbeat, backpressure, metrics
- [ ] `aquifer run`, `aquifer read`, `aquifer events`, `aquifer source test/sync`
- [ ] E2E: apply source → read as consumer → file change → SSE event → re-read
- **Gate:** a consumer with a read grant receives a value from both sources; a non-granted consumer gets 403; SSE never carries values.

### Phase 3 - Web UI
- [ ] Login (local + token; OIDC placeholder), auth context, CSRF/CSP
- [ ] Dashboard, items tree + detail, masked reveal with reason, sources, consumers, audit
- [ ] Policy editor + test panel + explain view
- [ ] URL state, dark/light, responsive, empty/error states, axe clean
- [ ] Playwright E2E + screenshot/GIF tasks
- **Gate:** every v1 action is possible from the UI; a11y tests pass; no secret in storage/logs.

### Phase 4 - Flags
- [ ] Flag model + validation + revisioning
- [ ] Evaluation engine + deterministic bucketing + context schema
- [ ] OpenFeature providers (Rust, TS) and `POST /v1/flags/evaluate`
- [ ] Flag UI with targeting/rollout/simulator; `flag.changed` SSE
- [ ] CLI `flag get|set|eval`
- **Gate:** same context always gets the same variant; percentage distribution test passes; flag changes arrive via SSE.

### Phase 5 - Federation
- [ ] `PROTOCOL.md` + types + fake-peer harness
- [ ] mTLS trust, `.well-known`, RFC 8693 token exchange
- [ ] `/v1/federation/read`, bundle, events, anti-loop, TTL/revocation
- [ ] Peer UI + `aquifer federation` CLI
- [ ] Cross-instance E2E with two servers and two databases
- **Gate:** A reads `edge/*` through B with an attenuated token; B's audit and A's audit share a trace; revoking the peer fails closed.

### Phase 6 - MCP and hardening
- [ ] MCP tools: `read_config`, `list_paths`, `evaluate_flag`, `check_policy`, `propose_change` (requires approval), `explain_decision`
- [ ] Streamable HTTP + stdio; tool annotations; stdout hygiene
- [ ] OIDC login, rate limits, SSO/SCIM later
- [ ] perf tests, chaos tests, docs, release v0.1.0
- **Gate:** an agent can read under policy, cannot bypass it, and every tool call is audited; `mise run check` and `coverage` green.

---

## 21. Open decisions

| # | Question | Recommendation | Owner |
|---|---|---|---|
| Q1 | Default port 8765 vs 8766 | **8766** to coexist with `mymessages` | you |
| Q2 | Policy tier 1 shape: roles only or roles + groups | roles + groups | you |
| Q3 | Does v1 store secret values at all | no (metadata + memory cache) | you |
| Q4 | Vaultwarden auth: master password, API key, or external helper | API key/credential ref first; document master-password fallback | you |
| Q5 | OIDC in v1 or v1.1 | v1.1; local + PAT first | you |
| Q6 | License | Apache-2.0 | you |
| Q7 | Federation default | pull-only, hop limit 2 | you |
| Q8 | Flag evaluation local or server-side | server API + OpenFeature provider | you |

---

## 22. Immediate next steps (after approval)

1. Write `AGENTS.md` with the stack, layout, commands and security rules from this plan.
2. Scaffold the Cargo workspace, web app, `mise` tasks and CI.
3. Implement Phase 0 gates (health, version, config, logging, web shell).
4. Write `docs/ARCHITECTURE.md` and ADR-0001 (stack) + ADR-0002 (policy engine).
5. Start Phase 1 with the manifest schema and the SQLite migrations.

This plan follows the engineering guides for backend, frontend, CLI and build hygiene: versioned API, problem+json, migrations, MDC logging, metrics, OpenAPI, MCP + SKILL, ≥80% coverage, E2E, a11y, test-ID stripping, gitleaks, `mise` tasks, non-root container, release metadata and rollback docs.
