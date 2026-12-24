#!/usr/bin/env bash
# Rebuilds every spike and prints its download size (wasm-opt + brotli/gzip).
# Needs: rust >= 1.98 + wasm32-unknown-unknown, wasm-bindgen-cli 0.2.130, npm ci in this folder.
set -euo pipefail
# Never use $FEATURES here: it emits proposals that shipping browsers still reject.
FEATURES="--enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue --enable-simd"
cd "$(dirname "$0")"
OUT=${OUT:-$PWD/dist}
one() { # dir tag [cargo args]
  local dir=$1 tag=$2; shift 2
  local tgt=${TGT:-$PWD/target}/$tag lib
  (cd "$dir" && CARGO_TARGET_DIR=$tgt cargo ${TOOLCHAIN:-} build -q --release --target wasm32-unknown-unknown "$@")
  lib=$(basename "$dir" | tr - _)
  wasm-bindgen --target web --out-dir "$OUT/$tag" --out-name x "$tgt/wasm32-unknown-unknown/release/$lib.wasm"
  node_modules/.bin/wasm-opt ${WASM_OPT:--Os} $FEATURES "$OUT/$tag/x_bg.wasm" -o "$OUT/$tag/x_bg.wasm"
}
want() { [ $# -eq 0 ] || [ -z "${ONLY:-}" ] || [[ " $ONLY " == *" $1 "* ]]; }
WASM_OPT=-O3 one kernel kernel
want canvas2d && one size/canvas2d canvas2d
want webgl2 && one size/webgl2 webgl2
want leptos && one size/leptos-hello leptos
want vello && one size/vello-hello vello
want wgpu-gpu && one size/wgpu-tri wgpu-gpu --features webgpu
want wgpu-both && one size/wgpu-tri wgpu-both --features webgpu,webgl
want eframe-glow && one size/eframe-hello eframe-glow --features glow
want eframe-wgpu && one size/eframe-hello eframe-wgpu --features wgpu
want bevy && one size/bevy-hello bevy
node sizes.mjs "$OUT"
