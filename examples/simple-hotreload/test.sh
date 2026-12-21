#!/usr/bin/env bash
# Scripted demo test: two HTML consumers must see a config change made in Aquifer.
#
# Requires: the debug binary (cargo build), node and curl.
# Runs everything natively; the Docker Compose file is for the manual demo.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="$ROOT/examples/simple-hotreload"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
WORK="$(mktemp -d)"
ENV_FILE="$EXAMPLES/config/.env"
BACKUP="$WORK/env.backup"
SERVER_PID=""
A_PID=""
B_PID=""

cleanup() {
  for pid in "$A_PID" "$B_PID" "$SERVER_PID"; do
    if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
  done
  if [ -f "$BACKUP" ]; then cp "$BACKUP" "$ENV_FILE"; fi
  rm -rf "$WORK"
}
trap cleanup EXIT

cp "$ENV_FILE" "$BACKUP"
if [ ! -x "$BIN" ]; then
  echo "missing $BIN - run: cargo build" >&2
  exit 1
fi

export AQUIFER_DB="$WORK/aquifer.db"
export AQUIFER_MASTER_KEY_FILE="$WORK/aquifer.key"
export AQUIFER_WEB_DIR="$ROOT/web/dist"
export AQUIFER_BIND="127.0.0.1:8799"
export AQUIFER_LOG="warn"

cd "$EXAMPLES"
"$BIN" serve >"$WORK/server.log" 2>&1 &
SERVER_PID=$!
for _ in $(seq 1 80); do
  curl -sf http://127.0.0.1:8799/healthz >/dev/null 2>&1 && break
  sleep 0.25
done
if ! curl -sf http://127.0.0.1:8799/healthz >/dev/null; then
  echo "server did not start:" >&2
  cat "$WORK/server.log" >&2
  exit 1
fi

"$BIN" apply -f aquifer >/dev/null
TOKEN="$("$BIN" token create --consumer demo-web --scopes read 2>/dev/null | head -1)"
if [ -z "$TOKEN" ]; then
  echo "could not create a demo token" >&2
  exit 1
fi

PORT=8801 AQUIFER_URL=http://127.0.0.1:8799 AQUIFER_TOKEN="$TOKEN" SERVICE_NAME="Demo A" \
  "$NODE" demo/server.mjs >"$WORK/a.log" 2>&1 &
A_PID=$!
PORT=8802 AQUIFER_URL=http://127.0.0.1:8799 AQUIFER_TOKEN="$TOKEN" SERVICE_NAME="Demo B" \
  "$NODE" demo/server.mjs >"$WORK/b.log" 2>&1 &
B_PID=$!

for _ in $(seq 1 80); do
  if curl -sf http://127.0.0.1:8801/ >/dev/null 2>&1 && curl -sf http://127.0.0.1:8802/ >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done

assert_contains() {
  local url="$1" expected="$2" body
  if ! body="$(curl -fsS "$url")"; then
    echo "FAIL: $url is unreachable" >&2
    exit 1
  fi
  case "$body" in
    *"$expected"*) echo "ok: $url contains '$expected'" ;;
    *)
      echo "FAIL: $url does not contain '$expected'" >&2
      echo "$body" >&2
      exit 1
      ;;
  esac
}

assert_contains http://127.0.0.1:8801/ "hello world"
assert_contains http://127.0.0.1:8802/ "hello world"

# Change the config the same way the WebUI does: apply a Flag manifest.
ADMIN_TOKEN="$(grep -o 'aq_[a-z0-9]*_[A-Za-z0-9_-]*' "$WORK/server.log" | head -1)"
if [ -z "$ADMIN_TOKEN" ]; then
  echo "could not find the bootstrap admin token" >&2
  exit 1
fi
echo "changing demo-greeting through the API (same call as the UI)..."
curl -fsS -X POST http://127.0.0.1:8799/v1/resources/Flag \
  -H "Authorization: Bearer $ADMIN_TOKEN" \
  -H 'content-type: application/json' \
  --data '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"Flag","metadata":{"name":"demo-greeting","namespace":"default"},"spec":{"type":"string","default":"hello aquifer","enabled":true}}' \
  >/dev/null

for _ in $(seq 1 40); do
  if curl -fsS http://127.0.0.1:8801/ | grep -q 'hello aquifer' &&
    curl -fsS http://127.0.0.1:8802/ | grep -q 'hello aquifer'; then
    break
  fi
  sleep 0.5
done

assert_contains http://127.0.0.1:8801/ "hello aquifer"
assert_contains http://127.0.0.1:8802/ "hello aquifer"
echo "PASS: both demo services hot-reloaded the value changed through the API/UI"
