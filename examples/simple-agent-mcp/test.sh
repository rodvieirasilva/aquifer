#!/usr/bin/env bash
# Agent demo: drive `aquifer mcp` over stdio with a tiny JSON-RPC client.
#
# Requires: the debug binary (cargo build) and node.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="$ROOT/examples/simple-agent-mcp"
BIN="${AQUIFER_BIN:-$ROOT/target/debug/aquifer}"
NODE="${NODE:-node}"
WORK="$(mktemp -d)"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

[ -x "$BIN" ] || { echo "build first: cargo build" >&2; exit 1; }

export AQUIFER_DB="$WORK/aquifer.db"
export AQUIFER_MASTER_KEY_FILE="$WORK/aquifer.key"
export AQUIFER_WEB_DIR="$ROOT/web/dist"
export AQUIFER_LOG="info"

printf 'GREETING=hello from aquifer\n' >"$WORK/.env"
cd "$WORK"
"$BIN" init >/dev/null 2>&1
"$BIN" apply -f "$EXAMPLES/aquifer" >/dev/null

AQUIFER_MCP_CONSUMER=agent "$NODE" "$EXAMPLES/agent.mjs" "$BIN"
echo "PASS: the MCP agent drove aquifer mcp over stdio"
