#!/usr/bin/env bash
# Checks the workspace: formatting, compiling, lints, unit tests.
# Without arguments: everything except SDL (default members). With arguments: they replace the
# scope, e.g. `tools/check.sh -p arl-model`.
set -euo pipefail
cd "$(dirname "$0")/.."

if [ -f /workspace/arl-cache/rust/env.sh ]; then
    . /workspace/arl-cache/rust/env.sh
fi

if [ $# -eq 0 ]; then
    scope=(--workspace --exclude arl-display-sdl3 --exclude arl-app)
else
    scope=("$@")
fi

if cargo fmt --version >/dev/null 2>&1; then
    cargo fmt --all --check
else
    echo "rustfmt is not installed: formatting not checked"
fi

nice -n 10 cargo check "${scope[@]}" --all-targets

if cargo clippy --version >/dev/null 2>&1; then
    nice -n 10 cargo clippy "${scope[@]}" --all-targets -- -D warnings
else
    echo "clippy is not installed: lints not checked"
fi

nice -n 10 cargo test "${scope[@]}"

# The THEA1200 front end in C: its unit tests on Linux, with sanitizers (a few seconds).
if [ $# -eq 0 ]; then
    nice -n 10 make -s -C amiga test
fi
