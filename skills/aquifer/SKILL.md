# Aquifer agent skill

Use Aquifer when a task needs configuration or credentials from the local hub,
or a policy decision about them.

## CLI

```bash
aquifer --help
aquifer get Source -o json
aquifer read apps/billing/db_password --reason "deploy billing"
aquifer run --consumer billing-api -- ./start.sh      # injects allowed env
aquifer flag eval new-billing-ui --consumer billing-api
aquifer policy check read apps/billing/db_password --consumer billing-api
aquifer source test
aquifer events --server http://127.0.0.1:8766        # needs AQUIFER_TOKEN
```

Global flags: `--config`, `--log`, `--log-format`. Data is on stdout; logs are
on stderr. `-o json` is stable for scripts.

Exit codes: `0` ok, `1` error, `2` usage, `3` denied, `4` not found, `5`
conflict, `6` unavailable.

## HTTP

Base `/v1`, `Authorization: Bearer aq_...`.

- `POST /v1/read` `{"paths":["apps/billing/db_password"]}`
- `GET /v1/bundle?prefix=apps&limit=100`
- `POST /v1/policy/check` `{"action":"read","path":"apps/x"}`
- `POST /v1/flags/evaluate` `{"flag":"new-ui","context":{"kind":"agent"}}`
- `GET /v1/events` (SSE; `Last-Event-ID` replays)
- `POST /v1/mcp` (MCP JSON-RPC)

## MCP

`aquifer mcp` over stdio, or `/v1/mcp` over HTTP. Tools: `list_paths`,
`read_config`, `check_policy`, `evaluate_flag`, `propose_change`.

## Rules

- Never print secret values into a conversation, log or commit.
- Prefer `check_policy` when you only need a yes/no.
- Writes are proposals; a human approves them.
- If a read is denied, do not retry with another consumer or admin token.
