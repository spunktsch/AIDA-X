#!/usr/bin/env bash
# Build AIDA-X WebAssembly target (`TICKET-012`, strategy 2b):
#   - DSP: `aidadx_web_dsp` compiled with Emscripten (`wasm32-unknown-emscripten` + C++ RTNeural)
#   - UI:  `aidadx_web` compiled with `wasm-bindgen` (`wasm32-unknown-unknown` + egui/wgpu WebGPU/WebGL2)
#
# Usage:
#   bash scripts/build-web.sh [--mod] [--no-simd]

set -euo pipefail

VARIANT="standalone"
USE_SIMD=1
for arg in "$@"; do
  case "$arg" in
    --mod) VARIANT="mod" ;;
    --no-simd) USE_SIMD=0 ;;
    *) echo "Unknown flag: $arg" >&2; exit 2 ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

if [[ -f "$HOME/emsdk/emsdk_env.sh" ]]; then
  # shellcheck disable=SC1091
  source "$HOME/emsdk/emsdk_env.sh" >/dev/null
fi

if ! command -v emcc >/dev/null 2>&1; then
  echo "ERROR: Emscripten (emcc) not found. Install emsdk or source emsdk_env.sh." >&2
  exit 1
fi

SIMD_SUFFIX="simd"
if [[ "$USE_SIMD" -eq 1 ]]; then
  RUSTFLAGS_EXTRA="-C target-feature=+simd128"
else
  SIMD_SUFFIX="nosimd"
  RUSTFLAGS_EXTRA=""
fi

OUT_DIR="$REPO_ROOT/dist/web-${VARIANT}-${SIMD_SUFFIX}"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR/dsp" "$OUT_DIR/pkg"

echo "==> [1/4] Building aidadx_web_dsp (wasm32-unknown-emscripten, RTNeural, ${SIMD_SUFFIX})"
RUSTFLAGS="$RUSTFLAGS_EXTRA" cargo build -p aidadx_web_dsp \
  --target wasm32-unknown-emscripten --release --locked
cp target/wasm32-unknown-emscripten/release/aidadx_web_dsp.wasm "$OUT_DIR/dsp/aidadx_web_dsp.wasm"

echo "==> [2/4] Building aidadx_web (wasm32-unknown-unknown, ${VARIANT}, ${SIMD_SUFFIX})"
if [[ "$VARIANT" == "mod" ]]; then
  RUSTFLAGS="$RUSTFLAGS_EXTRA" cargo build -p aidadx_web \
    --target wasm32-unknown-unknown --release --locked --no-default-features --features mod
else
  RUSTFLAGS="$RUSTFLAGS_EXTRA" cargo build -p aidadx_web \
    --target wasm32-unknown-unknown --release --locked
fi

echo "==> [3/4] Running wasm-bindgen & wasm-opt (if available)"
if command -v wasm-bindgen >/dev/null 2>&1; then
  wasm-bindgen --target web --no-typescript --out-dir "$OUT_DIR/pkg" \
    target/wasm32-unknown-unknown/release/aidadx_web.wasm
else
  echo "WARN: wasm-bindgen not found; copying raw aidadx_web.wasm" >&2
  cp target/wasm32-unknown-unknown/release/aidadx_web.wasm "$OUT_DIR/pkg/aidadx_web_bg.wasm"
fi

if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -O3 --enable-simd -o "$OUT_DIR/dsp/aidadx_web_dsp.wasm" "$OUT_DIR/dsp/aidadx_web_dsp.wasm" || true
  if [[ -f "$OUT_DIR/pkg/aidadx_web_bg.wasm" ]]; then
    wasm-opt -O3 --enable-simd -o "$OUT_DIR/pkg/aidadx_web_bg.wasm" "$OUT_DIR/pkg/aidadx_web_bg.wasm" || true
  fi
fi

echo "==> [4/4] Staging shell & measuring gzipped bundle size"
cp web/index.html web/app.js web/worklet.js "$OUT_DIR/"

total_gz=$(find "$OUT_DIR" -type f -print0 | xargs -0 cat | gzip -c | wc -c)
echo "Total gzipped bundle size: ${total_gz} bytes ($(( total_gz / 1024 )) KiB)"
ls -lh "$OUT_DIR/dsp/aidadx_web_dsp.wasm" "$OUT_DIR/pkg/"
