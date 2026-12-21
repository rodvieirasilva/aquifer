#!/usr/bin/env bash
# Webhook demo: changing a Flag POSTs a signed payload to a tiny receiver.
#
# Requires: the debug binary (cargo build), node and curl.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="$ROOT/examples/simple-webhook"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
WORK="$(mktemp -d)"
API=http://127.0.0.1:8831
RECEIVER=http://127.0.0.1:8832
SRV=""
RECV=""
cleanup() {
  [ -n "$RECV" ] && kill "$RECV" 2>/dev/null || true
  [ -n "$SRV" ] && kill "$SRV" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

[ -x "$BIN" ] || { echo "build first: cargo build" >&2; exit 1; }

export AQUIFER_DB="$WORK/aquifer.db"
export AQUIFER_MASTER_KEY_FILE="$WORK/aquifer.key"
export AQUIFER_WEB_DIR="$ROOT/web/dist"
export AQUIFER_BIND="127.0.0.1:8831"
export AQUIFER_LOG="warn"
export AQUIFER_WEBHOOK_SECRET="demo-webhook-secret-$$"

cd "$WORK"
"$BIN" init >/dev/null 2>&1
ADMIN="$("$BIN" token create --consumer admin --kind admin --scopes admin,read,write 2>/dev/null | head -1)"
[ -n "$ADMIN" ] || { echo "could not create an admin token" >&2; exit 1; }
"$BIN" apply -f "$EXAMPLES/aquifer" >/dev/null

"$NODE" "$EXAMPLES/receiver.mjs" --port 8832 --out "$WORK/received.jsonl" >"$WORK/receiver.log" 2>&1 &
RECV=$!
"$BIN" serve >"$WORK/server.log" 2>&1 &
SRV=$!
for _ in $(seq 1 80); do
  if curl -sf "$API/healthz" >/dev/null 2>&1 && curl -sf "$RECEIVER/healthz" >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done
if ! curl -sf "$API/healthz" >/dev/null || ! curl -sf "$RECEIVER/healthz" >/dev/null; then
  echo "stack did not start:" >&2
  cat "$WORK/server.log" "$WORK/receiver.log" >&2
  exit 1
fi
echo "ok: Aquifer on :8831 and the receiver on :8832"

echo "changing demo-greeting through the API (same call as the UI)..."
curl -fsS -X POST "$API/v1/resources/Flag" \
  -H "Authorization: Bearer $ADMIN" \
  -H 'content-type: application/json' \
  --data '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"Flag","metadata":{"name":"demo-greeting","namespace":"default"},"spec":{"type":"string","default":"hello aquifer","enabled":true}}' \
  >/dev/null

for _ in $(seq 1 40); do
  [ -s "$WORK/received.jsonl" ] && break
  sleep 0.25
done
if [ ! -s "$WORK/received.jsonl" ]; then
  echo "FAIL: the receiver got no webhook" >&2
  cat "$WORK/server.log" >&2
  exit 1
fi
echo "ok: receiver got a POST from Aquifer"

AQUIFER_WEBHOOK_SECRET="$AQUIFER_WEBHOOK_SECRET" "$NODE" "$EXAMPLES/verify.mjs" "$WORK/received.jsonl"
echo "PASS: a Flag change delivered a signed webhook to the receiver"
