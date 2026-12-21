#!/usr/bin/env bash
# Stop the proxy demo started by up.sh.
set -euo pipefail

RUN="$(cd "$(dirname "$0")" && pwd)/run"
for name in server upstream; do
  if [ -f "$RUN/$name.pid" ]; then
    kill "$(cat "$RUN/$name.pid")" 2>/dev/null || true
  fi
done
rm -rf "$RUN"
echo "proxy demo stopped"
