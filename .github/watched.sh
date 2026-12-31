#!/usr/bin/env bash
# Runs a command with the machine's free memory and disk in its log every two
# minutes: a runner that is starved is lost with no word of why.
# Usage: watched.sh <command> [argument…]
set -euo pipefail

watch() {
  while sleep 120; do
    memory=$(awk '/^MemAvailable/ {print int($2 / 1024)}' /proc/meminfo)
    swap=$(awk '/^SwapFree/ {print int($2 / 1024)}' /proc/meminfo)
    disk=$(df -m --output=avail / | tail -1 | tr -d ' ')
    echo "== free: $memory MB memory, $swap MB swap, $disk MB disk"
  done
}
watch &
watcher=$!
trap 'kill "$watcher" 2>/dev/null || true' EXIT
"$@"
