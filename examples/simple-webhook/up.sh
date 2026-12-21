#!/usr/bin/env bash
# Bring the webhook demo up and leave it running for manual testing.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="$ROOT/examples/simple-webhook"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
RUN="$EXAMPLES/run"
API=http://127.0.0.1:8831

mkdir -p "$RUN"
if [ -f "$RUN/server.pid" ] && kill -0 "$(cat "$RUN/server.pid")" 2>/dev/null; then
  echo "already up: $API"
  exit 0
fi
[ -x "$BIN" ] || { echo "build first: cargo build" >&2; exit 1; }

export AQUIFER_DB="$RUN/aquifer.db"
export AQUIFER_MASTER_KEY_FILE="$RUN/aquifer.key"
export AQUIFER_WEB_DIR="$ROOT/web/dist"
export AQUIFER_BIND="127.0.0.1:8831"
export AQUIFER_LOG=warn
export AQUIFER_WEBHOOK_SECRET="$(cat "$RUN/webhook.secret" 2>/dev/null || head -c 24 /dev/urandom | base64)"
printf '%s' "$AQUIFER_WEBHOOK_SECRET" >"$RUN/webhook.secret"

cd "$RUN"
if [ ! -f aquifer.db ]; then
  "$BIN" init >/dev/null 2>&1
  "$BIN" apply -f "$EXAMPLES/aquifer" >/dev/null
fi
setsid nohup "$NODE" "$EXAMPLES/receiver.mjs" --port 8832 --out "$RUN/received.jsonl" >receiver.log 2>&1 &
echo $! >receiver.pid
setsid nohup "$BIN" serve >server.log 2>&1 &
echo $! >server.pid

for _ in $(seq 1 80); do
  curl -sf "$API/healthz" >/dev/null 2>&1 && break
  sleep 0.25
done
curl -sf "$API/healthz" >/dev/null || { echo "server did not start: $(tail -5 server.log)" >&2; exit 1; }
"$BIN" token create --consumer admin --kind admin --scopes admin,read,write 2>/dev/null | head -1 >admin_token

cat <<EOF
Webhook demo is up.

  Aquifer UI:      $API
  Receiver log:    $RUN/received.jsonl
  Signing secret:  $RUN/webhook.secret
  Admin token:     $RUN/admin_token

Change the flag (or do it in the UI):
  curl -s -X POST $API/v1/resources/Flag \\
    -H "Authorization: Bearer \$(cat $RUN/admin_token)" -H 'content-type: application/json' \\
    -d '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"Flag","metadata":{"name":"demo-greeting","namespace":"default"},"spec":{"type":"string","default":"hello aquifer","enabled":true}}'

Stop:
  mise r examples:simple-webhook:down
EOF
