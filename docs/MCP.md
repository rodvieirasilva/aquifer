# MCP

Aquifer exposes the same policy-governed services to agents through MCP.

## Transports

- **stdio:** `aquifer mcp` (stdout is JSON-RPC only; logs go to stderr).
- **Streamable HTTP:** `POST /v1/mcp` with `Authorization: Bearer ...`.

The consumer used for policy is:

- stdio: `AQUIFER_MCP_CONSUMER` (default `admin`), namespace
  `AQUIFER_MCP_NAMESPACE` (default `default`).
- HTTP: the authenticated caller.

Run agents with a dedicated, least-privilege consumer, not `admin`.

## Tools

| Tool | Kind | Description |
|---|---|---|
| `list_paths` | read | List item paths and source prefixes in a namespace. |
| `read_config` | read | Read one path through policy; the decision and read are audited. |
| `check_policy` | read | Ask for a decision without reading a value. |
| `evaluate_flag` | read | Evaluate a flag for the current consumer and attributes. |
| `propose_change` | proposal | Create a pending proposal; never applies it. |
| `list_resources` | management | List resources of a kind. Admin only. |
| `get_resource` | management | Read one resource. Admin only. |
| `create_resource` | management | Create/replace a resource. Admin only, audited. |
| `update_resource` | management | Update with optional `expected_revision`. Admin only. |
| `delete_resource` | management | Delete a resource. Admin only, audited. |
| `apply_manifests` | management | Apply full manifests. Admin only. |
| `list_tokens` | management | List credential metadata for a consumer. Admin only; never returns a token. |
| `create_token` | management | Issue a scoped token; the plaintext is returned once. Admin only, audited. |
| `revoke_token` | management | Revoke a credential by prefix. Admin only, audited. |

Management tools mirror the HTTP API: same manifest validation, same audit
trail, same admin gate. Every write also lands in `resource_events`; a running
server tails that table and pushes an SSE invalidation, so changes made from the
CLI or a stdio MCP session take effect without a restart.

`list_tokens`, `create_token` and `revoke_token` reuse the `/v1/auth/tokens`
store logic and the same `token.create`/`token.revoke` audit actions. A token is
returned in plaintext exactly once, by `create_token`; listing only ever shows
prefix, last4, scopes and dates.

Tool annotations include `readOnlyHint`, `destructiveHint` and
`idempotentHint`, so hosts can present them correctly.

## Example

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_config","arguments":{"path":"apps/billing/db_password"}}}
```

A tool error is returned as a normal result with `isError: true` and a text
content item, not a JSON-RPC protocol error.

## Proxy mode

Aquifer can sit in front of another MCP server as a policy-enforcing gateway.
Declare the upstream as an `McpUpstream` resource:

```yaml
apiVersion: rodvieirasilva.github.io/aquifer/v1
kind: McpUpstream
metadata:
  name: echo
  namespace: default
spec:
  url: http://127.0.0.1:9000/mcp   # http:// and https:// are both supported
  credential_ref: env:ECHO_TOKEN # optional bearer token for the upstream
  tools: ["initialize", "tools/list", "search"]  # empty = every operation
  enabled: true
```

Callers send JSON-RPC to `POST /v1/mcp/proxy/{name}` with the normal bearer
token. The handler:

1. loads the `McpUpstream` from the caller's namespace (404 when missing or
   disabled) and derives the operation: `params.name` for `tools/call`,
   otherwise the JSON-RPC `method`;
2. rejects operations outside `spec.tools` when that list is non-empty;
3. asks the policy engine about resource `mcp/<name>/<operation>` with action
   `mcp.call` (the usual path-prefix matching applies, so a grant on
   `mcp/<name>` covers its operations, and admins are always allowed);
4. audits the decision as action `mcp.proxy`, resource
   `mcp/<name>/<operation>`, source `<name>`, with a `trace_id` (the
   `x-request-id` header or a generated UUID) and no secret values;
5. only when allowed, forwards the JSON-RPC body to `spec.url` with an optional
   bearer token resolved from `credential_ref`, a 15 second timeout, and
   returns the upstream JSON response.

A denied call is `403`, a missing/disabled upstream `404`, and an upstream
failure or non-2xx response `502`. Plain HTTP is supported for local or
sidecar upstreams; use HTTPS across untrusted networks.

## Safety

- Reads are policy-gated and audited exactly like HTTP reads.
- `propose_change` inserts into `proposals`; an admin must decide it. There is
  no MCP tool that mutates resources.
- Never place secret values in prompts, logs or tool descriptions. If an agent
  does not need the value, prefer `check_policy` or a brokered capability.
- Stdio mode reserves stdout: any `println!` in the MCP path is a bug.
