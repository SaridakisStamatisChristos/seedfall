#!/usr/bin/env bash
# Build the static site into dist/. Needs Rust with the wasm32-unknown-unknown
# target. If wasm-opt (Binaryen) is installed the module is made smaller.
set -euo pipefail
cd "$(dirname "$0")/.."
target=wasm32-unknown-unknown
# SEEDFALL_CARGO_FLAGS exists for machines that build std from source.
# shellcheck disable=SC2086
cargo build --release --locked -p seedfall-engine --target "$target" ${SEEDFALL_CARGO_FLAGS:-}
rm -rf dist && mkdir dist
cp -R web/. dist/
wasm=target/$target/release/seedfall_engine.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
    --enable-mutable-globals --enable-reference-types --enable-multivalue "$wasm" -o dist/seedfall.wasm
else
  cp "$wasm" dist/seedfall.wasm
fi
echo "dist/ ready, seedfall.wasm is $(wc -c <dist/seedfall.wasm) bytes"
