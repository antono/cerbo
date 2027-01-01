#!/usr/bin/env bash
# Run a command that compiles in one of the machine's few build slots:
#
#   scripts/build-slot.sh cargo check --locked -p cerbo-core
#   scripts/build-slot.sh nix build .#cerbo --cores 4 --max-jobs 1
#
# All checkouts share the slots, so a few builds run side by side and the rest
# wait. The first slot is always given; the others only while enough memory is
# free. Slot 1 is the lock file that was the only one before, so a checkout
# that still takes it with `flock` is counted too.
set -euo pipefail

slots="${CERBO_BUILD_SLOTS:-3}"
free_gib="${CERBO_BUILD_FREE_GIB:-24}"
lock="${CERBO_BUILD_LOCK:-/tmp/cerbo-build.lock}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"

[ $# -gt 0 ] || { echo "usage: $0 <command> [argument...]" >&2; exit 2; }

# Inside a slot already: a script that takes one calls another that does.
[ -z "${CERBO_BUILD_SLOT:-}" ] || exec "$@"

available_gib() { awk '/^MemAvailable:/ { print int($2 / 1048576) }' /proc/meminfo; }

said=
while :; do
  for ((slot = 1; slot <= slots; slot++)); do
    ((slot == 1)) || (($(available_gib) >= free_gib)) || break
    file="$lock"
    ((slot == 1)) || file="$lock.$slot"
    exec 9>>"$file"
    if flock --nonblock 9; then
      [ -z "$said" ] || echo "build-slot: slot $slot of $slots" >&2
      status=0
      # The command does not inherit the lock: a daemon it leaves running
      # would keep the slot.
      CERBO_BUILD_SLOT="$slot" "$@" 9>&- || status=$?
      exit "$status"
    fi
  done
  [ -n "$said" ] || echo "build-slot: waiting for one of $slots build slots" >&2
  said=1
  sleep 1
done
