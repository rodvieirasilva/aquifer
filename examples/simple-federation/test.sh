#!/usr/bin/env bash
# Federation demo: two Aquifer instances; the hub reads an edge secret through
# a peer token and both audit logs are checked.
#
# Requires: the debug binary (cargo build), node and curl.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="$ROOT/examples/simple-federation"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
WORK="$(mktemp -d)"
API_EDGE=http://127.0.0.1:8841
API_HUB=http://127.0.0.1:8842
EDGE_PID=""
HUB_PID=""
cleanup() {
  [ -n "$HUB_PID" ] && kill "$HUB_PID" 2>/dev/null || true
  [ -n "$EDGE_PID" ] && kill "$EDGE_PID" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

[ -x "$BIN" ] || { echo "build first: cargo build" >&2; exit 1; }

mkdir -p "$WORK/edge" "$WORK/hub"
SECRET_VALUE="edge-token-$$"
printf 'APP__TOKEN=%s\n' "$SECRET_VALUE" >"$WORK/.env"
EDGE_DB="$WORK/edge/aquifer.db"
EDGE_KEY="$WORK/edge/aquifer.key"
HUB_DB="$WORK/hub/aquifer.db"
HUB_KEY="$WORK/hub/aquifer.key"
edge_cli() { AQUIFER_DB="$EDGE_DB" AQUIFER_MASTER_KEY_FILE="$EDGE_KEY" "$@"; }
hub_cli() { AQUIFER_DB="$HUB_DB" AQUIFER_MASTER_KEY_FILE="$HUB_KEY" "$@"; }

cd "$WORK"
edge_cli "$BIN" init >/dev/null 2>&1
hub_cli "$BIN" init >/dev/null 2>&1
edge_cli "$BIN" apply -f "$EXAMPLES/edge/aquifer.yaml" >/dev/null
hub_cli "$BIN" apply -f "$EXAMPLES/hub/aquifer.yaml" >/dev/null

PEER_TOKEN="$(edge_cli "$BIN" token create --consumer hub --kind peer --scopes peer:hub 2>/dev/null | head -1)"
APP_TOKEN="$(hub_cli "$BIN" token create --consumer app --scopes read 2>/dev/null | head -1)"
ADMIN_EDGE="$(edge_cli "$BIN" token create --consumer admin --kind admin --scopes admin,read,write 2>/dev/null | head -1)"
ADMIN_HUB="$(hub_cli "$BIN" token create --consumer admin --kind admin --scopes admin,read,write 2>/dev/null | head -1)"
for token in "$PEER_TOKEN" "$APP_TOKEN" "$ADMIN_EDGE" "$ADMIN_HUB"; do
  [ -n "$token" ] || { echo "could not create a demo token" >&2; exit 1; }
done

AQUIFER_DB="$EDGE_DB" AQUIFER_MASTER_KEY_FILE="$EDGE_KEY" AQUIFER_BIND=127.0.0.1:8841 \
  AQUIFER_WEB_DIR="$ROOT/web/dist" AQUIFER_LOG=warn "$BIN" serve >"$WORK/edge/server.log" 2>&1 &
EDGE_PID=$!
AQUIFER_DB="$HUB_DB" AQUIFER_MASTER_KEY_FILE="$HUB_KEY" AQUIFER_BIND=127.0.0.1:8842 \
  AQUIFER_WEB_DIR="$ROOT/web/dist" AQUIFER_LOG=warn AQUIFER_PEER_TOKEN="$PEER_TOKEN" \
  "$BIN" serve >"$WORK/hub/server.log" 2>&1 &
HUB_PID=$!

for _ in $(seq 1 100); do
  if curl -sf "$API_EDGE/healthz" >/dev/null 2>&1 && curl -sf "$API_HUB/healthz" >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done
if ! curl -sf "$API_EDGE/healthz" >/dev/null || ! curl -sf "$API_HUB/healthz" >/dev/null; then
  echo "instances did not start:" >&2
  cat "$WORK/edge/server.log" "$WORK/hub/server.log" >&2
  exit 1
fi
echo "ok: edge on :8841 and hub on :8842"

READ="$(curl -fsS -X POST "$API_HUB/v1/read" \
  -H "Authorization: Bearer $APP_TOKEN" -H 'content-type: application/json' \
  -d '{"paths":["federated/edge/app/token"]}')"
VALUE="$(printf '%s' "$READ" | grep -o '"value":"[^"]*"' | head -1 | cut -d'"' -f4)"
if [ "$VALUE" != "$SECRET_VALUE" ]; then
  echo "FAIL: expected '$SECRET_VALUE', got '$VALUE': $READ" >&2
  exit 1
fi
echo "ok: hub read the edge value through the federated source"

curl -fsS "$API_EDGE/v1/audit?limit=100" -H "Authorization: Bearer $ADMIN_EDGE" >"$WORK/edge/audit.json"
curl -fsS "$API_HUB/v1/audit?limit=100" -H "Authorization: Bearer $ADMIN_HUB" >"$WORK/hub/audit.json"
"$NODE" "$EXAMPLES/verify.mjs" edge "$WORK/edge/audit.json"
"$NODE" "$EXAMPLES/verify.mjs" hub "$WORK/hub/audit.json"
echo "PASS: the hub read through federation and both audits show it"
