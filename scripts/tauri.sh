#!/usr/bin/env bash
# `bun run tauri ...`: the Tauri CLI. For `dev` (also `android dev`) in a
# checkout whose dev server is not on 1420 (scripts/dev-ports.sh), it points
# Tauri's devUrl at this checkout's Vite port.
set -euo pipefail

port=${CERBO_DEV_PORT:-1420}
args=()
done=
for arg in "$@"; do
  args+=("$arg")
  # `dev` is the first or the second word; later words belong to the app.
  if [ -z "$done" ] && [ "${#args[@]}" -le 2 ] && [ "$arg" = dev ] && [ "$port" != 1420 ]; then
    args+=(--config "{\"build\":{\"devUrl\":\"http://localhost:$port\"}}")
    done=1
  fi
done
# The dev shell names the libraries the prebuilt CLI needs (devenv.nix).
if [ -n "${CERBO_TAURI_CLI_LIBRARY_PATH:-}" ]; then
  export LD_LIBRARY_PATH="$CERBO_TAURI_CLI_LIBRARY_PATH${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
exec tauri "${args[@]}"
