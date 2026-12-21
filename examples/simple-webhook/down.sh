#!/usr/bin/env bash
# Stop the webhook demo started by up.sh.
set -euo pipefail

RUN="$(cd "$(dirname "$0")" && pwd)/run"
for name in server receiver; do
  if [ -f "$RUN/$name.pid" ]; then
    kill "$(cat "$RUN/$name.pid")" 2>/dev/null || true
  fi
done
rm -rf "$RUN"
echo "webhook demo stopped"
