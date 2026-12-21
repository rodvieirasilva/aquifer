#!/usr/bin/env bash
# Bring the federation demo up (edge + hub) and leave it running.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="$ROOT/examples/simple-federation"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
RUN="$EXAMPLES/run"
API_EDGE=http://127.0.0.1:8841
API_HUB=http://127.0.0.1:8842

mkdir -p "$RUN/edge" "$RUN/hub"
if [ -f "$RUN/hub/server.pid" ] && kill -0 "$(cat "$RUN/hub/server.pid")" 2>/dev/null; then
  echo "already up: $API_EDGE and $API_HUB"
  exit 0
fi
[ -x "$BIN" ] || { echo "build first: cargo build" >&2; exit 1; }

cd "$RUN"
if [ ! -f .env ]; then
  printf 'APP__TOKEN=demo-%s\n' "$(head -c 8 /dev/urandom | base64)" >.env
fi
EDGE_DB="$RUN/edge/aquifer.db"
EDGE_KEY="$RUN/edge/aquifer.key"
HUB_DB="$RUN/hub/aquifer.db"
HUB_KEY="$RUN/hub/aquifer.key"
edge_cli() { AQUIFER_DB="$EDGE_DB" AQUIFER_MASTER_KEY_FILE="$EDGE_KEY" "$@"; }
hub_cli() { AQUIFER_DB="$HUB_DB" AQUIFER_MASTER_KEY_FILE="$HUB_KEY" "$@"; }

if [ ! -f "$EDGE_DB" ] || [ ! -f "$HUB_DB" ]; then
  edge_cli "$BIN" init >/dev/null 2>&1 || true
  hub_cli "$BIN" init >/dev/null 2>&1 || true
  edge_cli "$BIN" apply -f "$EXAMPLES/edge/aquifer.yaml" >/dev/null
  hub_cli "$BIN" apply -f "$EXAMPLES/hub/aquifer.yaml" >/dev/null
fi
PEER_TOKEN="$(edge_cli "$BIN" token create --consumer hub --kind peer --scopes peer:hub 2>/dev/null | head -1)"
edge_cli "$BIN" token create --consumer admin --kind admin --scopes admin,read,write 2>/dev/null | head -1 >"$RUN/edge/admin_token"
hub_cli "$BIN" token create --consumer app --scopes read 2>/dev/null | head -1 >"$RUN/hub/app_token"
hub_cli "$BIN" token create --consumer admin --kind admin --scopes admin,read,write 2>/dev/null | head -1 >"$RUN/hub/admin_token"
[ -n "$PEER_TOKEN" ] || { echo "could not create the peer token" >&2; exit 1; }

AQUIFER_DB="$EDGE_DB" AQUIFER_MASTER_KEY_FILE="$EDGE_KEY" AQUIFER_BIND=127.0.0.1:8841 \
  AQUIFER_WEB_DIR="$ROOT/web/dist" AQUIFER_LOG=warn \
  setsid nohup "$BIN" serve >edge/server.log 2>&1 &
echo $! >edge/server.pid
AQUIFER_DB="$HUB_DB" AQUIFER_MASTER_KEY_FILE="$HUB_KEY" AQUIFER_BIND=127.0.0.1:8842 \
  AQUIFER_WEB_DIR="$ROOT/web/dist" AQUIFER_LOG=warn AQUIFER_PEER_TOKEN="$PEER_TOKEN" \
  setsid nohup "$BIN" serve >hub/server.log 2>&1 &
echo $! >hub/server.pid

for _ in $(seq 1 100); do
  curl -sf "$API_EDGE/healthz" >/dev/null 2>&1 && curl -sf "$API_HUB/healthz" >/dev/null 2>&1 && break
  sleep 0.25
done
curl -sf "$API_EDGE/healthz" >/dev/null || { echo "edge did not start: $(tail -5 edge/server.log)" >&2; exit 1; }
curl -sf "$API_HUB/healthz" >/dev/null || { echo "hub did not start: $(tail -5 hub/server.log)" >&2; exit 1; }

cat <<EOF
Federation demo is up.

  Edge:         $API_EDGE   (admin: $RUN/edge/admin_token)
  Hub:          $API_HUB    (admin: $RUN/hub/admin_token, app: $RUN/hub/app_token)

Read the edge secret through the hub:
  curl -s -X POST $API_HUB/v1/read \\
    -H "Authorization: Bearer \$(cat $RUN/hub/app_token)" -H 'content-type: application/json' \\
    -d '{"paths":["federated/edge/app/token"]}'

Both audit logs (Hub and Edge -> Audit) show the read.

Stop:
  mise r examples:simple-federation:down
EOF
