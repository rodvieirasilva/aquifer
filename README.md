<p align="center">
  <img src="docs/assets/aquifer-logo.svg" alt="Aquifer logo" width="120" />
</p>

<h1 align="center">Aquifer</h1>

**One vault for humans, services and agents.**

Aquifer is a secrets and configuration hub: a single source of truth where a
person, a running service and an AI agent all read the same data, each one
seeing only what it is allowed to see, and changes propagate to consumers
live without a redeploy.

```text
  humans            services                agents
  (web UI,          (SDKs, CLI,             (MCP: tools,
   mobile, CLI)      hot reload)             resources, prompts)
        \               |                     /
         \              v                    /
          +------- Aquifer -------+
          |  protocol + policy engine    |
          |  (who may read what, when)   |
          +-------+------+------+--------+
                  |      |      |
              Bitwarden Vaultwarden Dashlane    <- source adapters
              1Password  OpenBao/Vault  SOPS        ("vault connectors")
              .env file  ...  Aquifer itself <- source = anything
```

## Status

v0.1 is implemented and usable as a homelab/early product:

- Rust/Axum server with SQLite, one `/v1` API and an embedded React WebUI
- CLI: `init`, `serve`, `apply`, `plan`, `export`, `validate`, `get`, `delete`,
  `token`, `read`, `run`, `events`, `flag`, `policy`, `source`, `federation`,
  `mcp`, `doctor`, `completions`
- Manifest-first configuration: every resource is YAML/JSON applied with
  `aquifer apply`; the WebUI is just another client
- Sources: `env` (process env + `.env` globs), `vaultwarden` (HTTP machine API
  or Bitwarden CLI), `aquifer` (federated instance)
- Policy: grants (RBAC) + conditional policies (IP/CIDR, time window, consumer
  kind, attributes, source, sensitivity), default deny, explicit deny wins
- Flags: boolean/string/number/JSON, targeting rules and deterministic
  percentage rollout
- Hot reload: SSE invalidation stream with replay, per-consumer filtering and
  no secret values in events
- Federation: peer tokens, delegated path prefixes, hop limit and shared trace
  ids across audits
- MCP over stdio and HTTP: full CRUD on resources (admin-gated and audited), plus
  policy-gated config reads, flag evaluation and change proposals
- Hot reload everywhere: every write lands in `resource_events`; the server tails
  it and pushes SSE invalidations, so CLI, MCP and WebUI changes take effect while
  the server is running
- Webhooks: matching events POST to configured endpoints with an HMAC signature,
  so a service can be notified when its config changed
- Per-resource overrides on top of `aquifer.toml`: source poll interval and event
  filters, webhook timeout/retries, and audit retention by source/event
  (`Retention` manifests)
- `docker-compose.yml` and `process-compose.yml` for local stacks
- Manifest JSON Schema: `aquifer schema show|export|validate`, also wired into
  `aquifer apply`/`validate`
- Friendly REST CRUD for every kind (`/v1/sources`, `/v1/flags`, ...), per-kind
  schemas at `/v1/schema/{kind}`, and OpenAPI 3.1 at `/openapi.json` with a
  browsable reference at `/docs`
- Audit log with a hash chain; tokens stored as hashes only

See [docs/PLAN.md](docs/PLAN.md) for the full plan and status, and
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the design.

<p align="center">
  <img src="docs/assets/aquifer-demo.gif" alt="Aquifer WebUI: dashboard, secrets, flags, policies, audit" width="900" />
</p>

## Why

Homelabs and small teams end up with three disconnected worlds:

- humans keep passwords in a password manager (Bitwarden, Dashlane, 1Password)
- services keep `.env` files scattered on each host
- agents get handed yet another copy as environment variables or plain files

The same secret ends up in five places, nobody knows which copy is current,
and revoking it means touching every host. Aquifer collapses that into one
policy/audit/delivery point while the sources keep their own truth.

## Quick start

Requirements: Rust, Node, and [mise](https://mise.jdx.dev) (or run the
equivalent commands yourself).

```bash
mise run web:install
mise run web:build
mise run dev            # prints a bootstrap admin token once, serves :8766
```

Open <http://localhost:8766>, paste the token, and apply the examples:

```bash
aquifer apply -f aquifer/
```

Or stay in the terminal:

```bash
aquifer init                                  # database + master key + token
aquifer apply -f aquifer/
aquifer get Consumer -o json
aquifer read apps/billing/db_password --reason "local check"
aquifer run --consumer billing-api -- env | grep APP_
aquifer schema export --out schemas           # editor/external validator
aquifer schema validate -f aquifer/
```

## How it fits together

```
web/  React 19 + TanStack Router/Query + Tailwind v4
src/  Rust: domain · store · policy · flags · sources · server · cli · mcp
```

- **Sources are adapters.** Aquifer does not require migration: a secret can
  stay in Bitwarden, Vaultwarden, OpenBao, SOPS or a `.env` file.
- **One identity model.** Every consumer is a human, service, agent or peer
  with roles, attributes and scoped tokens.
- **One decision point.** Reads, watches, federation and MCP all call the same
  policy engine.
- **Delivery, not just storage.** SSE tells consumers what changed; they
  re-read through policy.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Plan and phases](docs/PLAN.md)
- [Policy](docs/POLICY.md)
- [Protocol (API, SSE, federation)](docs/PROTOCOL.md)
- [Source adapters](docs/ADAPTERS.md)
- [MCP](docs/MCP.md)
- [Security](docs/SECURITY.md)
- [Landscape research](docs/research-landscape.md)
- [Agent skill](skills/aquifer/SKILL.md)

## Non-goals (for now)

- replacing your password manager's UI. It can keep being the human front-end.
- storing secrets in git. Encrypted GitOps files (SOPS) are a source, not the hub.
- being a general-purpose identity provider.
- being a full feature-experimentation platform.

## Name

An aquifer is the underground layer that every well, spring and river draws
from: one hidden source, many outlets. That is the model: a single policy and
delivery point feeding people, services and agents, each drawing only what its
policy allows.

## License

Apache-2.0.
