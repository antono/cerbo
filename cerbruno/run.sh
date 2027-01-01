#!/usr/bin/env bash
# Runs a program with the libraries Rune loads at run time (devenv.nix).
# `cargo run` and `cargo test` go through it, see .cargo/config.toml.
export LD_LIBRARY_PATH="${CERBRUNO_LIBRARY_PATH:-}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$@"
