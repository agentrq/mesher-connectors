#!/usr/bin/env bash
# Copyright 2026 Contextual, Inc. https://mesher.sh
# This notice may not be modified or removed.
# SPDX-License-Identifier: Apache-2.0
#
# Runs the checks CI runs, for the whole workspace (crates/kit and every
# connector under connectors/<category>/):
#
#   scripts/ci.sh [fmt|clippy|test|coverage|build|node|licenses]...
#   (no job: all but licenses)
#
# fmt: cargo fmt --check. clippy: on the host and on wasm32-wasip2, warnings
# are errors. test: cargo test on the host. coverage: the tests again under
# cargo llvm-cov, failing below 100% lines, functions and regions
# (scripts/check-coverage.mjs; needs cargo install --locked cargo-llvm-cov).
# build: the wasm32-wasip2 release build, which also checks every
# manifest.json and skill (mesher_sdk::manifest! and skills! fail the build on
# a broken one). node: the repository tests under test/ (mesher-manifest.json
# against connectors/, the coverage gate's own tests). licenses: every
# dependency has a licence deny.toml allows (cargo deny check licenses; needs
# cargo install --locked cargo-deny).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

job() {
  case "$1" in
    fmt) cargo fmt --all --check ;;
    clippy)
      cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
      cargo clippy --locked --workspace --target wasm32-wasip2 -- -D warnings
      ;;
    test) cargo test --locked --workspace --all-features ;;
    coverage) node scripts/check-coverage.mjs ;;
    build) cargo build --locked --workspace --release --target wasm32-wasip2 ;;
    node) node --test test/*.test.mjs ;;
    licenses) cargo deny --locked check licenses ;;
    *) echo "unknown job $1: use fmt, clippy, test, coverage, build, node or licenses" >&2; exit 2 ;;
  esac
}

[ $# -gt 0 ] || set -- fmt clippy test coverage build node
for name in "$@"; do
  echo "== $name" >&2
  job "$name"
done
