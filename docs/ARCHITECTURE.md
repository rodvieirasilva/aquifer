# Architecture

Aquifer is a policy-aware delivery plane for secrets and configuration. It
does not try to be the only vault: it brokers values from sources that already
hold the truth, decides per consumer, and delivers changes to humans,
services and agents.

## Components

```
                    ┌──────────────── Aquifer (one binary) ────────────────┐
  humans ──────────►│  Axum /v1 API ──► services ──► policy engine         │
  services ────────►│      │                 │            │               │
  agents (MCP) ────►│      │                 ▼            ▼               │
                    │      │            SQLite store   grants/policies    │
                    │      │            (metadata,      (decision)        │
                    │      │             audit)                           │
                    │      ▼                                              │
                    │  SSE hub  ◄── source poller                         │
                    │      │           │                                 │
                    └──────┼───────────┼─────────────────────────────────┘
                           │           ▼
                    consumers   env · Vaultwarden · federated Aquifer
```

- **API** (`src/server/routes`): REST under `/v1`, RFC 9457 errors, SSE at
  `/v1/events`, MCP at `/v1/mcp`, federation at `/v1/federation/read`.
- **Services** (`src/policy`, `src/flags`, `src/sources`, `src/store`): the
  same functions used by HTTP, CLI and MCP.
- **WebUI** (`web/`): a client of the API. It never talks to SQLite.
- **CLI** (`src/cli`): can run against the local database (admin tasks) or
  stream events from a server.
- **MCP** (`src/mcp`): tools over stdio or HTTP; reads go through the same
  policy path and are audited; writes become pending proposals.

## Read path

1. Caller authenticates with a bearer token (`server/auth.rs`): prefix lookup,
   constant-time hash comparison, expiry/revocation check, consumer load.
2. `POST /v1/read` resolves each path (`routes/data.rs`):
   - exact `Item` resource → its `source` + `key`, or
   - longest matching `Source.prefix` → remainder is the source key.
3. Build a `ResourceRef` and call `policy::authorize`.
4. Decision: admin bypass, explicit deny, permit (grant or policy), default deny.
5. If allowed, build the adapter and read. If not, return a denial reason.
6. Audit the decision and read (metadata only, never the value).

`aquifer run`, MCP `read_config`, federation reads and the WebUI all use the
same resolve → decide → read sequence.

## Sources

`SourceAdapter` (`src/sources`) is async and object-safe:

```rust
async fn probe(&self) -> SourceHealth;
async fn list(&self, prefix: &str) -> Result<Vec<String>, SourceError>;
async fn read(&self, key: &str) -> Result<SecretValue, SourceError>;
async fn snapshot(&self) -> Result<BTreeMap<String, String>, SourceError>; // fingerprints only
```

Adapters: `env` (process env + `.env` files), `vaultwarden` (HTTP machine API
or the Bitwarden CLI), `aquifer` (another instance). `SecretValue` has a
redacting `Debug` and zeroizes on drop.

## Policy

`src/policy/engine.rs` is pure and unit-tested. A request is a principal
(human/service/agent/peer with roles and attributes), an action, a resource
(path, namespace, source, sensitivity) and context (IP, time, MFA). Grants are
the RBAC baseline; policies add conditions. Evaluation order is
**admin → explicit deny → permit → default deny**.

## Events

`EventHub` is a `tokio::sync::broadcast` channel plus a bounded ring buffer for
`Last-Event-ID` replay. Events carry `id`, `kind`, `namespace`, optional `path`
and `source`, and a timestamp. They never carry values. The SSE route filters
each event by the subscriber's read policy and by optional `prefix`/`kinds`
query parameters. On backpressure the subscriber loses events and clients
should resync (the UI simply invalidates its queries).

## Federation

A peer is a consumer of kind `peer` with a token scoped `peer:<name>`. Inbound
requests must match both:

1. the `FederationPeer.paths` delegation list, and
2. a normal policy grant for the peer principal.

The handler propagates a trace id and a hop count (limit 2), reads through the
same source/policy path and audits each entry. The transport is bearer-token
HTTPS in v0.1; mTLS and RFC 8693 token exchange are the planned upgrade.

## Storage

SQLite (WAL, foreign keys, busy timeout) with versioned, additive migrations:

| Table | Purpose |
|---|---|
| `resources` | Every manifest: kind, namespace, name, JSON spec, revision |
| `credentials` | Token hash, prefix, last4, scopes, expiry, revocation |
| `audit_log` | Append-only, hash-chained records |
| `settings` | Instance id and small server state |
| `source_state` | Last health, etag and value fingerprints per source |
| `proposals` | Agent-proposed changes awaiting a human decision |
| `schema_migrations` | Applied migration versions |

Secret values are not stored. The poller stores only SHA-256 fingerprints of
values, to detect changes without keeping the values.

## Trust boundaries

- Browser ↔ server: bearer token in memory, same-origin, no token persistence.
- Consumer ↔ server: bearer token; workload identity is a future auth method.
- Server ↔ source: source credentials from `env:`/`file:` references.
- Peer ↔ peer: bearer peer token in v0.1.
- Server ↔ SQLite: file permissions; the master key file is `0600`.

## Failure modes

- A source down: reads for it fail; health is reported; cached values are only
  used when policy explicitly allows stale (not implemented yet).
- SSE dropped: clients resync by refetching; the ring buffer covers short gaps.
- Policy engine error: fail closed.
- Federation peer down: the federated source is unhealthy; no fallback to
  another source with the same path.

## Deployment

One binary serves API, WebUI, SSE and MCP HTTP. The container is non-root
(UID 10001), listens on `0.0.0.0:8766` and stores state under `/data`. SQLite
keeps it homelab-friendly; Postgres is a later option if concurrency demands
it.

## Implemented in v0.1 vs planned

Implemented: manifests/apply/export, SQLite store, audit chain, tokens,
grants/policies with typed conditions, env/Vaultwarden/federation sources,
batch read, bundle, flags with targeting/rollout, SSE with replay/filtering,
federation read with delegation, MCP tools (stdio + HTTP), CLI, WebUI, tests.

Planned: OIDC/SSO, mTLS + token exchange for federation, OpenAPI/Swagger,
Playwright E2E, screenshots/GIF automation, Postgres, source push mode,
approval workflow for proposals, OpenFeature providers, Cedar tier.
