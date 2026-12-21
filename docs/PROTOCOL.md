# Protocol

## Protocol names and the matrix

Every delivery path has a protocol name:

| Name | Entry point |
|---|---|
| `http` | `/v1/read`, `/v1/bundle` |
| `sse` | `/v1/events` |
| `websocket` | `/v1/ws` |
| `mcp-http` | `/v1/mcp`, `/v1/mcp/proxy/{name}` |
| `mcp-stdio` | `aquifer mcp` |
| `federation` | `/v1/federation/read` |
| `cli` | local `aquifer read`, `run`, `policy check` |

`[protocols] enabled` in `aquifer.toml` is the global list (all seven by
default). A protocol missing from it is rejected with 403 on its entry point,
and MCP stdio refuses to start.

`Consumer.spec.protocols`, `Source.spec.protocols` and `Item.spec.protocols`
narrow the matrix per resource. Empty always inherits; a non-empty list must
contain the protocol. Consumers are checked at the entry point, sources and
items after a read resolves its target (a per-path denial, not a request
error).

## HTTP API conventions

- Base path `/v1`. Public ops endpoints are `/healthz`, `/readyz`, `/version`,
  `/metrics`, `/.well-known/aquifer.json`.
- Auth: `Authorization: Bearer aq_<prefix>_<secret>`.
- JSON in/out; errors are RFC 9457 `application/problem+json` with `type`,
  `title`, `status`, `detail`.
- Timestamps are RFC 3339 UTC.
- Lists are `{ "<kind>": { "items": [...] } }` for resources and
  `{ "records": [...] }` for audit.
- Mutations accept an `Idempotency-Key` where a retry could duplicate work
  (the header is reserved; v0.1 writes are already upserts or unique).
- Resource paths may contain `/`, so single-resource endpoints use query
  parameters: `GET /v1/resources/{kind}/one?namespace=default&name=apps/x/y`.

### Friendly resource routes

Each kind also has a friendly alias over the same store/service code (never a
second implementation):

| Path | Kind |
|---|---|
| `/v1/sources` | `Source` |
| `/v1/consumers` | `Consumer` |
| `/v1/flags` | `Flag` |
| `/v1/grants` | `Grant` |
| `/v1/policies` | `Policy` |
| `/v1/items` | `Item` |
| `/v1/webhooks` | `Webhook` |
| `/v1/retention` | `Retention` |
| `/v1/schemas` | `Schema` |
| `/v1/mcp-upstreams` | `McpUpstream` |
| `/v1/federation/peers` | `FederationPeer` |

Each alias supports `GET` (list, optional `?namespace`), `POST`
(create/replace from a full `Manifest` or `{metadata, spec}`), and
`GET`/`PUT`/`PATCH`/`DELETE` on `/{name}?namespace=`. `PATCH` shallow-merges
top-level spec fields (`null` removes one) and metadata keys other than the
identity. Listing and reading stay admin-only; writes require `write`.

`GET /v1/schema` returns the full manifest JSON Schema and
`GET /v1/schema/{kind}` one kind's spec schema (the same documents the WebUI
uses to generate forms).

OpenAPI 3.1 is served at `/openapi.json`, with a human-readable reference at
`/docs`.

## SSE event contract

`GET /v1/events` with `Accept: text/event-stream`.

Optional query parameters: `prefix` (path prefix) and `kinds`
(comma-separated event kinds). `Last-Event-ID` replays from the bounded ring
buffer; an unknown id simply yields no replay.

```
event: item.changed
id: 42
data: {"id":42,"kind":"item.changed","namespace":"default","path":"apps/billing/db_password","source":"env","at":"2026-12-20T18:00:00Z"}
```

Kinds: `item.changed`, `item.deleted`, `flag.changed`, `policy.changed`,
`source.changed`, `federation.peer.changed`, `resource.changed`.

Delivery is **at-least-once**: HTTP handlers publish directly and the
`resource_events` tail republishes changes made by other processes. Treat every
event as an invalidation and refetch; do not treat it as a state transition.

Rules:

- No event contains a secret value. `path` is a name, never a value.
- Events are filtered per subscriber by the read policy. A consumer without
  access to a path does not learn it exists from the stream.
- The stream sends keep-alive comments; clients ignore unknown fields.
- Backpressure drops events. Clients should treat a gap as "refetch".

## WebSocket event contract

`GET /v1/ws` upgrades to a WebSocket. The route always exists; when
`[websocket] enabled = false` it answers 403 with a clear message.

Browsers cannot set `Authorization` on a WebSocket, so the token travels as a
subprotocol (comma-separated list, never the query string):

```
Sec-WebSocket-Protocol: bearer.aq_<prefix>_<secret>, aquifer.v1
```

The server selects `aquifer.v1` in the upgrade response. A missing or invalid
token is 401.

Frame contract:

- Server text frames use the same JSON event envelope as the SSE `data:` line.
- Client `{"type":"ping"}` → `{"type":"pong"}`.
- Client `{"type":"subscribe","prefix":"apps","kinds":["item.changed"]}`
  replaces this connection's filter and replies
  `{"type":"subscribed","prefix":"apps","kinds":["item.changed"]}`. Omitted
  fields clear that part of the filter.
- Unknown message types reply `{"type":"error","error":"..."}`.

Events are filtered with the same read policy as SSE (protocol `websocket`).
`Last-Event-ID` replays from the bounded ring. The server sends ping frames
every `[websocket] ping_interval`; `[websocket] max_message_size` bounds client
messages; when `[websocket] allowed_origins` is non-empty the browser `Origin`
must match one entry (`*` matches any; requests without `Origin` are allowed).
No frame ever carries a secret value.

## Federation v0.1

Trust: bearer peer token (`peer:<name>`), TLS recommended, mTLS planned.

Inbound: `POST /v1/federation/read`

```http
Authorization: Bearer aq_...        # scope peer:edge
X-Aquifer-Hop: 1
X-Request-Id: 0f8...
Content-Type: application/json

{"paths": ["edge/app/token"]}
```

```json
{
  "peer": "edge",
  "trace_id": "0f8...",
  "entries": [
    {
      "path": "edge/app/token",
      "allowed": true,
      "value": "...",
      "sensitive": true,
      "version": null,
      "reason": "ok"
    }
  ]
}
```

- Hop limit: requests with `X-Aquifer-Hop > 2` are rejected.
- A path must be covered by `FederationPeer.paths` *and* by policy for the peer.
- Each entry is audited on the serving side with `peer`, `trace_id` and `hop`.
- Denials are per entry, not per request, so one bad path does not hide the rest.
- `direction: pull` is the only implemented direction.

Discovery: `GET /.well-known/aquifer.json` returns the instance id, version,
public URL, `federation_api: "/v1/federation"` and supported auth.

## MCP

- stdio: `aquifer mcp` (JSON-RPC lines on stdout, logs on stderr).
- HTTP: `POST /v1/mcp` with the normal bearer token.
- Proxy: `POST /v1/mcp/proxy/{name}` forwards JSON-RPC to an `McpUpstream`
  after policy allows `mcp.call` on `mcp/{name}/{operation}`.
- Tools: `list_paths`, `read_config`, `check_policy`, `evaluate_flag`,
  `propose_change`, plus the management tools `list_resources`, `get_resource`,
  `create_resource`, `update_resource`, `delete_resource`, `apply_manifests`.

See [MCP.md](MCP.md).

## Webhooks

A `Webhook` resource notifies an external service when matching events are
published:

```yaml
kind: Webhook
spec:
  url: https://hooks.example.com/aquifer
  events: ["item.changed", "flag.changed"]   # exact, `item.*`, or `*`
  prefix: apps/billing                       # optional path filter
  credential_ref: env:AQUIFER_WEBHOOK_SECRET # optional HMAC secret
  enabled: true
```

Delivery is `POST` with the event metadata only (never a value):

```http
X-Aquifer-Event: item.changed
X-Aquifer-Delivery: 6f1c...
X-Aquifer-Signature: sha256=<hex HMAC-SHA256 of the raw body>

{"version":"1","delivery_id":"6f1c...","instance_id":"...","webhook":"billing-notify",
 "event":{"id":42,"kind":"item.changed","namespace":"default","path":"apps/billing/db_password","source":"env","at":"..."}}
```

Verify the signature over the raw body before parsing. Deliveries retry with
exponential backoff (`[webhooks] retries`, `timeout` in `aquifer.toml`). Webhook
resources are re-read per event, so edits take effect without a restart.

`headers` and `payload_template` are configurable per webhook. Both support
`{{...}}` placeholders: `webhook`, `delivery_id`, `instance_id`, `event.id`,
`event.kind`, `event.namespace`, `event.path`, `event.source`, `event.at`.
Reserved headers (`content-type`, `host`, `x-aquifer-event`,
`x-aquifer-delivery`, `x-aquifer-signature`) cannot be overridden, and the
signature always covers the final body, custom or default.

## Compatibility

Within `/v1`, additive fields are allowed; removing or renaming a field is a
breaking change. The SSE event envelope and the federation response are part of
the v1 contract. Manifests carry `apiVersion: rodvieirasilva.github.io/aquifer/v1`.
