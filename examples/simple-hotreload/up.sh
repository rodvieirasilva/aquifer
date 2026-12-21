#!/usr/bin/env bash
# Bring the hot-reload demo up and leave it running for manual testing.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
RUN="$ROOT/examples/simple-hotreload/run"
API=http://127.0.0.1:8799

mkdir -p "$RUN"
if [ -f "$RUN/server.pid" ] && kill -0 "$(cat "$RUN/server.pid")" 2>/dev/null; then
  echo "already up: $API"
  exit 0
fi

export AQUIFER_DB="$RUN/aquifer.db"
export AQUIFER_MASTER_KEY_FILE="$RUN/aquifer.key"
export AQUIFER_WEB_DIR="$ROOT/web/dist"
export AQUIFER_BIND="0.0.0.0:${AQUIFER_DEMO_PORT:-8799}"
export AQUIFER_LOG=warn

cd "$ROOT/examples/simple-hotreload"
setsid nohup "$BIN" serve >"$RUN/server.log" 2>&1 &
echo $! >"$RUN/server.pid"
for _ in $(seq 1 80); do
  curl -sf "$API/healthz" >/dev/null 2>&1 && break
  sleep 0.25
done
if ! curl -sf "$API/healthz" >/dev/null; then
  echo "server did not start:" >&2
  tail -20 "$RUN/server.log" >&2
  exit 1
fi
ADMIN="$(grep -o 'aq_[a-z0-9]*_[A-Za-z0-9_-]*' "$RUN/server.log" | head -1)"
[ -n "$ADMIN" ] || { echo "server did not start: $(tail -5 "$RUN/server.log")" >&2; exit 1; }

"$BIN" apply -f aquifer >/dev/null
TOKEN="$("$BIN" token create --consumer demo-web --scopes read 2>/dev/null | head -1)"
echo "$ADMIN" >"$RUN/admin_token"
echo "$TOKEN" >"$RUN/token"

PORT=8801 AQUIFER_URL="$API" AQUIFER_TOKEN="$TOKEN" SERVICE_NAME="Demo A" \
  setsid nohup "$NODE" demo/server.mjs >"$RUN/a.log" 2>&1 &
echo $! >"$RUN/a.pid"
PORT=8802 AQUIFER_URL="$API" AQUIFER_TOKEN="$TOKEN" SERVICE_NAME="Demo B" \
  setsid nohup "$NODE" demo/server.mjs >"$RUN/b.log" 2>&1 &
echo $! >"$RUN/b.pid"

cat <<EOF
Hot-reload demo is up.

  Demo A:       http://127.0.0.1:8801
  Demo B:       http://127.0.0.1:8802
  Aquifer UI:   $API
  Admin token:  $RUN/admin_token
  Consumer:     $RUN/token

Change demo-greeting in the UI (Flags -> Apply Flag manifest) and both pages
update live. Stop with: mise r examples:simple-hotreload:down
EOF
