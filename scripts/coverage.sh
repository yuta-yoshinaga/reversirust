#!/usr/bin/env bash
set -euo pipefail
command -v cargo >/dev/null || PATH="$HOME/.cargo/bin:$PATH"
if ! cargo llvm-cov --version >/dev/null 2>&1; then
  echo 'Install cargo-llvm-cov with: cargo install cargo-llvm-cov' >&2
  exit 2
fi
cargo llvm-cov --locked --fail-under-lines 80
