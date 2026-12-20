# Protocol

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
- Tools: `list_paths`, `read_config`, `check_policy`, `evaluate_flag`,
  `propose_change`.

See [MCP.md](MCP.md).

## Compatibility

Within `/v1`, additive fields are allowed; removing or renaming a field is a
breaking change. The SSE event envelope and the federation response are part of
the v1 contract. Manifests carry `apiVersion: rodvieirasilva.github.io/aquifer/v1`.
