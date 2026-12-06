#!/usr/bin/env bash
# Copyright 2026 Contextual, Inc. https://mesher.sh
# This notice may not be modified or removed.
# SPDX-License-Identifier: Apache-2.0
#
# Runs the checks CI runs:
#
#   [CI_PACKAGES=<cargo packages>] scripts/ci.sh [fmt|clippy|test|coverage|build|node|licenses]...
#   (no job: all but licenses)
#
# CI_PACKAGES picks the packages clippy, test, coverage and build check, as
# cargo arguments (-p openai -p anthropic). Unset or empty, they check the
# whole workspace (--workspace: crates/kit and every connector under
# connectors/<group>/<category>/). scripts/affected.mjs prints the packages a branch
# changed, which is what CI checks on a pull request:
#
#   p=$(node scripts/affected.mjs --base origin/main) && [ -n "$p" ] && CI_PACKAGES="$p" scripts/ci.sh clippy test
#
# fmt, node and licenses always cover the whole repository: they are cheap.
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

# An array, so each argument reaches cargo as one word and nothing else.
read -ra packages <<< "${CI_PACKAGES:---workspace}"
export CI_PACKAGES="${packages[*]}" # check-coverage.mjs reads it

job() {
  case "$1" in
    fmt) cargo fmt --all --check ;;
    clippy)
      cargo clippy --locked "${packages[@]}" --all-targets --all-features -- -D warnings
      cargo clippy --locked "${packages[@]}" --target wasm32-wasip2 -- -D warnings
      ;;
    test) cargo test --locked "${packages[@]}" --all-features ;;
    coverage) node scripts/check-coverage.mjs ;;
    build) cargo build --locked "${packages[@]}" --release --target wasm32-wasip2 ;;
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
