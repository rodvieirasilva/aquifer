#!/usr/bin/env bash
# One-command demo control.
#   ./examples/demo.sh up     build + start, wait, print instructions
#   ./examples/demo.sh down   stop and remove volumes
#   ./examples/demo.sh logs   follow logs
#   ./examples/demo.sh test   run the native scripted test

set -euo pipefail
cd "$(dirname "$0")"

case "${1:-up}" in
  up)
    docker compose up --build -d
    echo "waiting for the demo pages..."
    for _ in $(seq 1 150); do
      if curl -sf http://127.0.0.1:8081/ >/dev/null 2>&1 &&
        curl -sf http://127.0.0.1:8082/ >/dev/null 2>&1; then
        break
      fi
      sleep 2
    done
    cat DEMO.md
    ;;
  down)
    docker compose down -v
    ;;
  logs)
    docker compose logs -f
    ;;
  test)
    ./test.sh
    ;;
  *)
    echo "usage: $0 [up|down|logs|test]" >&2
    exit 2
    ;;
esac
