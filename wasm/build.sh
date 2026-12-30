#!/bin/sh
# Builds the core for the browser into site/src/wasm.
set -e
cd "$(dirname "$0")/.."
# SIMD is in every browser that also has the other parts the site needs (Safari 16.4 is the last to get it).
# The remapping keeps this folder's path, often with a user's name in it, out of the published files; tools/run has
# Cargo's own folder in here too. Encoded with Cargo's separator, octal 037, because a path may have spaces.
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "-Ctarget-feature=+simd128" "--remap-path-prefix=$PWD=.") \
  cargo build --release --target wasm32-unknown-unknown \
  -p crop-top-wasm -p crop-top-wasm-cut -p crop-top-wasm-heic -p crop-top-wasm-tiff -p crop-top-wasm-webp -p crop-top-wasm-write
# What the oldest browsers in docs/architecture.md have. With --all-features the optimiser writes
# newer forms that Safari 16 refuses to load.
features="--mvp-features --enable-simd --enable-bulk-memory --enable-bulk-memory-opt --enable-sign-ext
  --enable-mutable-globals --enable-nontrapping-float-to-int --enable-reference-types --enable-multivalue"
for name in crop_top_wasm crop_top_wasm_cut crop_top_wasm_heic crop_top_wasm_tiff crop_top_wasm_webp crop_top_wasm_write; do
  wasm-bindgen --target web --out-dir site/src/wasm "target/wasm32-unknown-unknown/release/$name.wasm"
  site/node_modules/.bin/wasm-opt -O3 $features -o "site/src/wasm/${name}_bg.wasm" "site/src/wasm/${name}_bg.wasm"
done
