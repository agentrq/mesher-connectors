#!/usr/bin/env bash
# Copyright 2026 Contextual, Inc. https://mesher.sh
# This notice may not be modified or removed.
# SPDX-License-Identifier: Apache-2.0
#
# Copies every connector mesher-manifest.json lists from the wasm32-wasip2
# release build to dist/<manifest name>.wasm, the asset name the catalog
# installs, and prints each path. Run it after
# cargo build --locked --workspace --release --target wasm32-wasip2.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
target="${CARGO_TARGET_DIR:-target}/wasm32-wasip2/release"

mkdir -p dist
node -e '
  const index = JSON.parse(require("fs").readFileSync("mesher-manifest.json", "utf8"));
  for (const { manifest } of index.connectors) console.log(manifest);
' | while read -r manifest; do
  dir="$(dirname "$manifest")"
  name="$(node -p "JSON.parse(require('fs').readFileSync('$manifest', 'utf8')).name")"
  crate="$(sed -n 's/^name *= *"\([^"]*\)".*/\1/p' "$dir/Cargo.toml" | head -n1)"
  cp "$target/${crate//-/_}.wasm" "dist/$name.wasm"
  echo "dist/$name.wasm"
done
