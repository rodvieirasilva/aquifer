# Hot-reload demo

Aquifer serves the greeting from `config/.env` and a `demo-greeting` flag to two
tiny HTML services. Change the flag in the WebUI (Flags -> Apply Flag manifest)
and both pages update over SSE, without a restart.

## Scripted test (no Docker)

```bash
cargo build
./examples/test.sh
```

It starts Aquifer, applies `examples/aquifer/`, starts the two demo servers,
asserts both show `hello world`, applies a new `demo-greeting` value through the
same `/v1/resources/Flag` call the WebUI uses, waits for the event + refetch, and
asserts both now show `hello aquifer`.

## Docker Compose

```bash
cd examples
docker compose up --build
# http://localhost:8081 and http://localhost:8082
```

The `setup` service applies the manifests and writes a demo token into `run/`,
which the two demo containers read. Edit `examples/config/.env` while the stack
is running; both pages change within about a second.

The compose stack runs as `${AQUIFER_UID:-1000}:${AQUIFER_GID:-1000}` so the bind
mounts are writable. Override those variables if your user id differs.

## Files

- `aquifer/` - Source (`env`, prefix `apps/demo`, 1s poll), Consumer and Grant.
- `config/.env` - the only value being delivered (`GREETING`).
- `demo/server.mjs` - fetches `/v1/bundle`, watches `/v1/events`, serves HTML.
- `docker-compose.yml` - Aquifer + setup + two demo services.
