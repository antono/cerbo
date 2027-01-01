#!/usr/bin/env bash
# Build the native desktop with its test socket and run its tests, from the dev
# shell. Nothing of it touches your display, vaults, settings or daemon.
#
#   desktop/test.sh                    everything
#   desktop/test.sh tree               unit tests of cerbo-ui-tree, then the
#                                      e2e tests in desktop/e2e/tests/tree*.rs
#   desktop/test.sh --e2e window hotk  only e2e tests of window.rs whose name
#                                      contains "hotk"
#
# KEEP_GOING=1 runs the remaining tests after one failed.
#
# Compiling takes one of the machine's build slots with at most four jobs
# (AGENTS.md, "Builds"); the tests themselves run without it.
set -euo pipefail
cd "$(dirname "$0")/.."

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-line-tables-only}"
keep=() failed=
[ -z "${KEEP_GOING:-}" ] || keep=(--no-fail-fast)
# run_tests <arguments of cargo test> [-- <arguments of the tests>]
run_tests() {
  local build=()
  for arg in "$@"; do
    [ "$arg" != -- ] || break
    build+=("$arg")
  done
  scripts/build-slot.sh cargo test --locked --no-run "${build[@]}"
  cargo test --locked "${keep[@]}" "$@" || { failed=1; [ -n "${KEEP_GOING:-}" ] || exit 1; }
}

crates=(cerbo-services cerbo-ui cerbo-test-driver cerbo-ui-markdown cerbo-ui-shell cerbo-ui-tree cerbo-ui-editor
  cerbo-ui-preview cerbo-ui-viewers cerbo-ui-knowledge cerbo-ui-vaults cerbo-ui-agent cerbo-gtk)

unit=1
if [ "${1:-}" = --e2e ]; then
  unit=
  shift
fi
area="${1:-}"
[ $# -eq 0 ] || shift

# The pages that WebKit shows inside the program.
bun run build:web-views
export CERBO_WEB_VIEWS=$PWD/build-web-views

target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
# The daemon of the tests, with the scripted agent beside it.
scripts/build-slot.sh cargo build --locked -p cerboid -p cerbo --bins
export CERBOID_BIN=$target/debug/cerboid

if [ -n "$unit" ]; then
  if [ -z "$area" ]; then
    run_tests "${crates[@]/#/-p}" --lib --bins
    run_tests -p cerbo-services --features test-utils --tests
    run_tests -p cerbo-ui-markdown --test view
  else
    case "$area" in
      services) crate=cerbo-services ;;
      base) crate=cerbo-ui ;;
      app | window) crate=cerbo-gtk ;;
      *) crate="cerbo-ui-$area" ;;
    esac
    # An e2e file need not belong to a crate of its own.
    if [[ " ${crates[*]} " == *" $crate "* ]]; then
      run_tests -p "$crate"
    fi
  fi
fi

scripts/build-slot.sh cargo build --locked -p cerbo-gtk --features cerbo-gtk/test-driver
scripts/build-slot.sh cargo build --locked "${crates[@]/#/-p}" --examples

tests=()
if [ -z "$area" ]; then
  tests=(--tests)
else
  for file in desktop/e2e/tests/"$area"*.rs; do
    [ -e "$file" ] && tests+=(--test "$(basename "$file" .rs)")
  done
  if [ ${#tests[@]} -eq 0 ]; then
    echo "no e2e tests in desktop/e2e/tests/$area*.rs"
    exit 0
  fi
fi
# Each test has an X server of its own, so they run side by side.
run_tests -p cerbo-gtk-e2e "${tests[@]}" -- "$@"
[ -z "$failed" ]
