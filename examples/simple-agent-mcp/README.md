# Agent MCP demo

`aquifer mcp` speaks JSON-RPC over stdio so a local agent can use Aquifer as an
MCP server. `agent.mjs` is a tiny client that spawns it and checks the
contract:

- `initialize` (server info) and `notifications/initialized`
- `tools/list`
- `tools/call` for `list_paths`, `read_config` and `propose_change`

It also asserts that every stdout line is a JSON-RPC response (nothing else)
and that stderr only holds logs. The agent consumer can read `apps/demo` and
propose changes, but `propose_change` only queues a pending proposal - it
never applies anything.

## Scripted test

```bash
cargo build
./examples/simple-agent-mcp/test.sh
```

The test creates a temp database, writes a demo `.env`, applies
`aquifer/agent.yaml`, then runs the agent as the `agent` consumer.

## Files

- `aquifer/agent.yaml` - env source, `agent` consumer (`mcp-stdio`) and grant.
- `agent.mjs` - the JSON-RPC client and assertions.
