#!/usr/bin/env bash
# Proxy demo: an MCP upstream is blocked by policy, then enabled by a grant.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
WORK="$(mktemp -d)"
SRV=""
UP=""
cleanup() {
  [ -n "$UP" ] && kill "$UP" 2>/dev/null || true
  [ -n "$SRV" ] && kill "$SRV" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

API=http://127.0.0.1:8899
export AQUIFER_DB="$WORK/aquifer.db"
export AQUIFER_MASTER_KEY_FILE="$WORK/aquifer.key"
export AQUIFER_WEB_DIR="$ROOT/web/dist"
export AQUIFER_BIND="127.0.0.1:8899"
export AQUIFER_LOG="warn"

[ -x "$BIN" ] || { echo "build first: cargo build" >&2; exit 1; }
cd "$WORK"
"$NODE" "$ROOT/examples/simple-proxy/upstream.mjs" --port 8898 >"$WORK/upstream.log" 2>&1 &
UP=$!
for _ in $(seq 1 40); do
  curl -sf -X POST http://127.0.0.1:8898/ -H 'content-type: application/json' -d '{}' >/dev/null 2>&1 && break
  sleep 0.25
done
"$BIN" serve >"$WORK/server.log" 2>&1 &
SRV=$!
for _ in $(seq 1 80); do
  curl -sf "$API/healthz" >/dev/null 2>&1 && break
  sleep 0.25
done
ADMIN="$(grep -o 'aq_[a-z0-9]*_[A-Za-z0-9_-]*' "$WORK/server.log" | head -1)"
[ -n "$ADMIN" ] || { echo "no admin token" >&2; exit 1; }

post() { curl -fsS -X POST "$API$1" -H "Authorization: Bearer $2" -H 'content-type: application/json' --data "$3"; }

post /v1/resources/McpUpstream "$ADMIN" '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"McpUpstream","metadata":{"name":"echo","namespace":"default"},"spec":{"url":"http://127.0.0.1:8898"}}' >/dev/null
post /v1/resources/Consumer "$ADMIN" '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"Consumer","metadata":{"name":"proxy-demo","namespace":"default"},"spec":{"kind":"service"}}' >/dev/null
TOKEN="$("$BIN" token create --consumer proxy-demo --scopes read 2>/dev/null | head -1)"

proxy() { curl -s -o "$WORK/out.json" -w '%{http_code}' -X POST "$API/v1/mcp/proxy/echo" -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' --data '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'; }

assert_blocked() {
  local code="$1"
  if [ "$code" != "403" ]; then
    echo "FAIL: expected 403, got $code: $(cat "$WORK/out.json")" >&2
    exit 1
  fi
  echo "ok: blocked (403)"
}

assert_enabled() {
  local code="$1"
  if [ "$code" != "200" ] || ! grep -q '"upstream":"echo"' "$WORK/out.json"; then
    echo "FAIL: expected 200 from upstream, got $code: $(cat "$WORK/out.json")" >&2
    exit 1
  fi
  echo "ok: enabled (200, upstream echoed)"
}

echo "calling the proxy before any grant..."
assert_blocked "$(proxy)"

echo "granting mcp.call on mcp/echo..."
post /v1/resources/Grant "$ADMIN" '{"apiVersion":"rodvieirasilva.github.io/aquifer/v1","kind":"Grant","metadata":{"name":"proxy-echo","namespace":"default"},"spec":{"consumer":"proxy-demo","resource":"mcp/echo","actions":["mcp.call"]}}' >/dev/null

echo "calling the proxy again..."
assert_enabled "$(proxy)"
echo "PASS: the proxy blocked the endpoint, then allowed it after the grant"
