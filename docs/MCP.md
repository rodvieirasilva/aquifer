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

Management tools mirror the HTTP API: same manifest validation, same audit
trail, same admin gate. Every write also lands in `resource_events`; a running
server tails that table and pushes an SSE invalidation, so changes made from the
CLI or a stdio MCP session take effect without a restart.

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

## Safety

- Reads are policy-gated and audited exactly like HTTP reads.
- `propose_change` inserts into `proposals`; an admin must decide it. There is
  no MCP tool that mutates resources.
- Never place secret values in prompts, logs or tool descriptions. If an agent
  does not need the value, prefer `check_policy` or a brokered capability.
- Stdio mode reserves stdout: any `println!` in the MCP path is a bug.
