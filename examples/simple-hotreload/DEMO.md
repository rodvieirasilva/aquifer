# Aquifer demo is up

| What | Where |
| --- | --- |
| Aquifer WebUI | http://localhost:8766 |
| Admin token | `examples/simple-hotreload/run/admin_token` |
| Demo A | http://localhost:8081 |
| Demo B | http://localhost:8082 |

## See hot reload

1. Open the WebUI and paste the token from `examples/simple-hotreload/run/admin_token`.
2. Go to **Flags**, open **Apply Flag manifest**, change `demo-greeting`'s
   `default` from `hello world` to `hello aquifer`, and press **Apply**.
3. Both demo pages update within a second - no restart.

The same thing works for policies, grants, sources and any other manifest in
the UI: writes land in `resource_events`, the server pushes an SSE event, and
subscribed services refetch through policy.

## Scripted test

```bash
mise run demo:test     # native, no Docker: starts Aquifer + 2 services and asserts
```

## Logs and teardown

```bash
mise run demo:logs
mise run demo:down
```
