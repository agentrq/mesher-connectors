#!/usr/bin/env bash
# Copyright 2026 Contextual, Inc. https://mesher.sh
# This notice may not be modified or removed.
# SPDX-License-Identifier: Apache-2.0
#
# Copies connectors from the wasm32-wasip2 release build to
# dist/<manifest name>.wasm, the asset name the catalog installs, and prints
# each path:
#
#   scripts/release-assets.sh [<name>...]
#
# The names are connectors the repository's indexes list (mesher-manifest.json
# and its category indexes); with none, every one of them. Run it after
# cargo build --locked --release --target wasm32-wasip2 for their packages
# (scripts/ci.sh build).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
target="${CARGO_TARGET_DIR:-target}/wasm32-wasip2/release"

mkdir -p dist
# The names reach node as arguments, never as code.
node --input-type=module -e '
  import { indexedConnectors } from "./scripts/release-plan.mjs"
  const connectors = indexedConnectors(process.cwd())
  const wanted = process.argv.slice(1)
  for (const name of wanted) {
    if (!connectors.some((connector) => connector.name === name)) throw new Error(`no connector named ${JSON.stringify(name)} in mesher-manifest.json`)
  }
  for (const { name, crate } of connectors) {
    if (wanted.length === 0 || wanted.includes(name)) console.log(`${name} ${crate}`)
  }
' "$@" | while read -r name crate; do
  cp "$target/${crate//-/_}.wasm" "dist/$name.wasm"
  echo "dist/$name.wasm"
done
