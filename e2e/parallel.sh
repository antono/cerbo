#!/usr/bin/env bash
# Runs the whole e2e suite split into shards that run at the same time, each
# an e2e/run.sh of its own: own Xvfb, own tauri-driver, own WebKitWebDriver.
#
#   e2e/parallel.sh [shards]     1 to 5 shards, 4 by default
#
# The shards write to log files; this prints a line per finished spec file,
# then the failures. The logs are kept only when something failed. For a few
# spec files use e2e/run.sh --spec.
# shellcheck disable=SC2329  # `stop` and what it calls run from a trap
set -euo pipefail
cd "$(dirname "$0")"

shards=${1:-4}
# A checkout owns ten ports from its driver port on (scripts/dev-ports.sh) and
# a shard takes two of them, so a sixth shard would use another checkout's.
if [ $# -gt 1 ] || ! [[ $shards =~ ^[1-5]$ ]]; then
  echo "usage: $0 [shards]   (1 to 5, 4 by default)" >&2
  exit 2
fi
driver_port=${CERBO_E2E_DRIVER_PORT:-4444}
native_port=${CERBO_E2E_NATIVE_PORT:-4445}

# Several windows on the real display would take the focus from each other.
unset CERBO_E2E_SHOW

logs=$(mktemp -d "${TMPDIR:-/tmp}/cerbo-e2e.XXXXXX")
pids=()
follower=

# Whether any process of the shards is left.
running() {
  local pid
  for pid in "${pids[@]}"; do
    if kill -0 -- "-$pid" 2>/dev/null; then return 0; fi
  done
  return 1
}

signal_shards() {
  local pid
  for pid in "${pids[@]}"; do
    kill "-$1" -- "-$pid" 2>/dev/null || true
  done
}

# The daemon of a session has a process group of its own and outlives a shard
# that was interrupted: find it by the variable the shards were started with.
# (Not by a temp directory per shard: the longer path does not fit the agent's
# Unix sockets.)
stop_daemons() {
  local environ
  for environ in /proc/[0-9]*/environ; do
    if grep -qszxF "CERBO_E2E_RUN=$logs" "$environ"; then
      environ=${environ#/proc/}
      kill "${environ%/environ}" 2>/dev/null || true
    fi
  done
}

# Stop everything the shards started: as Ctrl-C does, then harder.
stop() {
  trap '' INT TERM
  echo "e2e: stopping" >&2
  local signal
  for signal in INT TERM KILL; do
    signal_shards "$signal"
    for _ in {1..50}; do
      running || break 2
      sleep 0.2
    done
  done
  [ -z "$follower" ] || kill -- "-$follower" 2>/dev/null || true
  stop_daemons
  rm -rf "$logs"
  echo "e2e: stopped" >&2
  exit 130
}
trap stop INT TERM

# Job control gives each shard a process group, so that `stop` reaches its
# Xvfb and drivers too.
set -m
SECONDS=0
echo "e2e: $shards shards, logs in $logs"
for ((i = 1; i <= shards; i++)); do
  : > "$logs/shard-$i.log"
  CERBO_E2E_RUN=$logs CERBO_E2E_DRIVER_PORT=$((driver_port + 2 * (i - 1))) \
    CERBO_E2E_NATIVE_PORT=$((native_port + 2 * (i - 1))) \
    ./run.sh --shard="$i/$shards" > "$logs/shard-$i.log" 2>&1 < /dev/null &
  pids+=($!)
done
{ tail -q -n +1 -f "$logs"/shard-*.log | grep --line-buffered -E '^\[[0-9-]+\] (PASSED|FAILED)'; } &
follower=$!

failed=()
for ((i = 1; i <= shards; i++)); do
  wait "${pids[i - 1]}" || failed+=("$i")
done
sleep 1 # the follower prints the last lines
kill -- "-$follower" 2>/dev/null || true
wait "$follower" 2>/dev/null || true

count() { cat "$logs"/shard-*.log | grep -cE "^\[[0-9-]+\] $1" || true; }
echo
echo "e2e: $(count PASSED) spec files passed, $(count FAILED) failed, in $((SECONDS / 60)) min $((SECONDS % 60)) s"

if [ ${#failed[@]} -eq 0 ]; then
  rm -r "$logs"
  exit 0
fi
for i in "${failed[@]}"; do
  log=$logs/shard-$i.log
  echo
  echo "== shard $i of $shards failed: $log"
  if grep -qE '^\[[0-9-]+\] FAILED' "$log"; then
    grep -E '^\[[0-9-]+\] FAILED|✖' "$log"
  else
    # It stopped before its specs, e.g. no binary or a taken port.
    tail -n 20 "$log"
  fi
done
exit 1
