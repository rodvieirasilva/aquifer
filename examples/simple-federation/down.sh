#!/usr/bin/env bash
# Stop the federation demo started by up.sh.
set -euo pipefail

RUN="$(cd "$(dirname "$0")" && pwd)/run"
for side in edge hub; do
  if [ -f "$RUN/$side/server.pid" ]; then
    kill "$(cat "$RUN/$side/server.pid")" 2>/dev/null || true
  fi
done
rm -rf "$RUN"
echo "federation demo stopped"
