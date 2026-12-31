# shellcheck shell=bash
# Sourced by the dev shell (devenv.nix): gives this checkout its own ports, so
# that the main checkout and every git worktree can run the dev server and the
# e2e suite at the same time.
#
# A checkout has a slot. The main checkout is slot 0 and keeps the well-known
# ports; a worktree takes the lowest free slot the first time its shell
# starts and keeps it. Slots are files in `<git common dir>/cerbo-dev-ports/`,
# which all worktrees of a clone share: file N holds the path of the checkout
# that owns slot N. The slot of a removed worktree is free again.
#
#   CERBO_PORT_SLOT          the slot (set it yourself to force one)
#   CERBO_DEV_PORT           Vite dev server, also Tauri's devUrl   1420 + 10*slot
#   CERBO_DEV_HMR_PORT       Vite HMR with TAURI_DEV_HOST           1421 + 10*slot
#   CERBO_E2E_DRIVER_PORT    tauri-driver                           4444 + 10*slot
#   CERBO_E2E_NATIVE_PORT    WebKitWebDriver behind it              4445 + 10*slot
#                            (e2e/parallel.sh: up to four more pairs after it)
#   CERBO_CATALOG_PORT       design system showcase                 6100 + 10*slot
#   CERBO_INSPECTOR_PORT     WebKit inspector of `dev-debug`        9222 + 10*slot

_cerbo_port_slot() {
  local root common dir n owner fd
  root=$(git rev-parse --show-toplevel 2>/dev/null) || { echo 0; return; }
  common=$(git rev-parse --path-format=absolute --git-common-dir)
  # The main checkout: its .git is the common directory.
  if [ "$common" = "$root/.git" ]; then
    echo 0
    return
  fi
  dir=$common/cerbo-dev-ports
  if ! mkdir -p "$dir" 2>/dev/null || ! exec {fd}>"$dir/.lock"; then
    # No shared place to record a slot: one from the path, which may collide.
    echo "dev-ports: cannot write $dir, taking a slot from the path" >&2
    echo $(($(printf '%s' "$root" | cksum | cut -d' ' -f1) % 99 + 1))
    return
  fi
  flock "$fd"
  for n in $(seq 1 99); do
    if [ "$(cat "$dir/$n" 2>/dev/null)" = "$root" ]; then
      echo "$n"
      return
    fi
  done
  for n in $(seq 1 99); do
    owner=$(cat "$dir/$n" 2>/dev/null)
    if [ -z "$owner" ] || [ ! -e "$owner/.git" ]; then
      printf '%s\n' "$root" > "$dir/$n"
      echo "$n"
      return
    fi
  done
  echo "dev-ports: all 99 slots are taken, see $dir" >&2
  echo 0
}

# The function runs in a subshell, which also releases the lock.
CERBO_PORT_SLOT=${CERBO_PORT_SLOT:-$(_cerbo_port_slot)}
unset -f _cerbo_port_slot
export CERBO_PORT_SLOT
export CERBO_DEV_PORT=$((1420 + 10 * CERBO_PORT_SLOT))
export CERBO_DEV_HMR_PORT=$((1421 + 10 * CERBO_PORT_SLOT))
export CERBO_E2E_DRIVER_PORT=$((4444 + 10 * CERBO_PORT_SLOT))
export CERBO_E2E_NATIVE_PORT=$((4445 + 10 * CERBO_PORT_SLOT))
export CERBO_CATALOG_PORT=$((6100 + 10 * CERBO_PORT_SLOT))
export CERBO_INSPECTOR_PORT=$((9222 + 10 * CERBO_PORT_SLOT))
