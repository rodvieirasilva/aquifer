#!/usr/bin/env bash
# Bring the proxy demo up and leave it running for manual testing.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
RUN="$ROOT/examples/simple-proxy/run"
API=http://127.0.0.1:8899

mkdir -p "$RUN"
if [ -f "$RUN/server.pid" ] && kill -0 "$(cat "$RUN/server.pid")" 2>/dev/null; then
  echo "already up: $API"
  exit 0
fi

export AQUIFER_DB="$RUN/aquifer.db"
export AQUIFER_MASTER_KEY_FILE="$RUN/aquifer.key"
export AQUIFER_WEB_DIR="$ROOT/web/dist"
export AQUIFER_BIND="0.0.0.0:${AQUIFER_DEMO_PORT:-8899}"
export AQUIFER_LOG=warn

cd "$RUN"
setsid nohup "$NODE" "$ROOT/examples/simple-proxy/upstream.mjs" --port 8898 >upstream.log 2>&1 &
echo $! >upstream.pid
setsid nohup "$BIN" serve >server.log 2>&1 &
echo $! >server.pid

for _ in $(seq 1 80); do
  curl -sf "$API/healthz" >/dev/null 2>&1 && break
  sleep 0.25
done
ADMIN="$(grep -o 'aq_[a-z0-9]*_[A-Za-z0-9_-]*' server.log | head -1)"
[ -n "$ADMIN" ] || { echo "server did not start: $(tail -5 server.log)" >&2; exit 1; }

post() {
  curl -fsS -X POST "$API$1" -H "Authorization: Bearer $2" -H 'content-type: application/json' --data "$3" >/dev/null
}
post /v1/resources/McpUpstream "$ADMIN" '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"McpUpstream","metadata":{"name":"echo","namespace":"default"},"spec":{"url":"http://127.0.0.1:8898"}}'
post /v1/resources/Consumer "$ADMIN" '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"Consumer","metadata":{"name":"proxy-demo","namespace":"default"},"spec":{"kind":"service"}}'
"$BIN" token create --consumer proxy-demo --scopes read 2>/dev/null | head -1 >token
echo "$ADMIN" >admin_token

cat <<EOF
Proxy demo is up and the endpoint is BLOCKED (no grant yet).

  Aquifer UI:      $API
  Admin token:     $RUN/admin_token
  Upstream:        http://127.0.0.1:8898
  Consumer token:  $RUN/token

Try it (expect 403):
  curl -i -X POST $API/v1/mcp/proxy/echo \\
    -H "Authorization: Bearer $(cat token)" -H 'content-type: application/json' \\
    -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'

Enable it in the UI (Policies -> Apply Grant manifest), or:
  curl -s -X POST $API/v1/resources/Grant \\
    -H "Authorization: Bearer $ADMIN" -H 'content-type: application/json' \\
    -d '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"Grant","metadata":{"name":"proxy-echo","namespace":"default"},"spec":{"consumer":"proxy-demo","resource":"mcp/echo","actions":["mcp.call"]}}'

Stop:
  mise r examples:simple-proxy:down
EOF
