#!/usr/bin/env bash
# Checks for a finished change; `quick` skips the tests. dele-receipt runs this too.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
command -v cargo >/dev/null || PATH="$HOME/.cargo/bin:$PATH"
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
[[ ${1:-} == quick ]] || cargo test --locked
