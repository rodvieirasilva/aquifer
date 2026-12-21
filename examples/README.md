# Examples

| Example | Run | What it shows |
| --- | --- | --- |
| `simple-hotreload` | `mise r examples:simple-hotreload` | Two HTML services update when a flag changes through the UI/API. |
| `simple-proxy` | `mise r examples:simple-proxy` | The MCP proxy blocks an upstream, then allows it after a grant. |
| `simple-webhook` | `mise r examples:simple-webhook` | A flag change POSTs a signed payload to a tiny receiver (HMAC verified). |
| `simple-federation` | `mise r examples:simple-federation` | A hub reads an edge secret through a peer token; both audits trace it. |
| `simple-agent-mcp` | `mise r examples:simple-agent-mcp` | A tiny agent drives `aquifer mcp` over stdio (clean JSON-RPC). |

- Every test: `mise r examples:test`
- Docker demo stack: `mise r examples:up`, then `mise r examples:down`
- Each folder has its own README and a `test.sh` with assertions.

Adding an example: create `examples/<name>/` with a `test.sh` (exit non-zero on
failure), then add a `[tasks."examples:<name>"]` entry and include it in
`examples:test`.
