#!/usr/bin/env bash
# Build AIDA-X WebAssembly target (`TICKET-012`, strategy 2b):
#   - DSP: `aidadx_web_dsp` compiled as a staticlib and linked standalone via `emcc`
#          (`wasm32-unknown-emscripten` + C++ RTNeural)
#   - UI:  `aidadx_web` compiled with `wasm-bindgen` (`wasm32-unknown-unknown` + egui/wgpu WebGPU/WebGL2)
#
# Usage:
#   bash scripts/build-web.sh [--mod] [--no-simd]

set -euo pipefail

VARIANT="standalone"
USE_SIMD=1
MAX_BUNDLE_GZ_BYTES="${MAX_BUNDLE_GZ_BYTES:-5242880}" # 5 MiB gzipped budget

for arg in "$@"; do
  case "$arg" in
    --mod) VARIANT="mod" ;;
    --no-simd) USE_SIMD=0 ;;
    *) echo "Unknown flag: $arg" >&2; exit 2 ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

EMSDK_DIR="${EMSDK:-$HOME/emsdk}"
if [[ -f "$EMSDK_DIR/emsdk_env.sh" ]]; then
  # shellcheck disable=SC1091
  source "$EMSDK_DIR/emsdk_env.sh" >/dev/null
fi
if [[ -d "$EMSDK_DIR/upstream/bin" ]]; then
  export PATH="$PATH:$EMSDK_DIR/upstream/bin"
fi

if ! command -v em++ >/dev/null 2>&1; then
  echo "ERROR: Emscripten (em++) not found. Install emsdk or set EMSDK / source emsdk_env.sh." >&2
  exit 1
fi

if ! command -v wasm-bindgen >/dev/null 2>&1; then
  echo "ERROR: wasm-bindgen not found. Install wasm-bindgen-cli matching Cargo.lock." >&2
  exit 1
fi

SIMD_SUFFIX="simd"
if [[ "$USE_SIMD" -eq 1 ]]; then
  RUSTFLAGS_EXTRA="-C target-feature=+simd128"
  EMXX_SIMD_FLAGS=(-msimd128)
  WASM_OPT_FLAGS=(-O3 --enable-simd --enable-bulk-memory-opt --enable-nontrapping-float-to-int --enable-sign-ext --enable-exception-handling)
else
  SIMD_SUFFIX="nosimd"
  RUSTFLAGS_EXTRA=""
  EMXX_SIMD_FLAGS=()
  WASM_OPT_FLAGS=(-O3 --enable-bulk-memory-opt --enable-nontrapping-float-to-int --enable-sign-ext --enable-exception-handling)
fi

OUT_DIR="$REPO_ROOT/dist/web-${VARIANT}-${SIMD_SUFFIX}"
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR/dsp" "$OUT_DIR/pkg"

DSP_EXPORTS='["_aidax_web_dsp_alloc","_aidax_web_dsp_dealloc","_aidax_web_dsp_create","_aidax_web_dsp_destroy","_aidax_web_dsp_prepare","_aidax_web_dsp_reset","_aidax_web_dsp_set_param","_aidax_web_dsp_get_param","_aidax_web_dsp_set_extended_param","_aidax_web_dsp_get_extended_param","_aidax_web_dsp_set_internal_bpm","_aidax_web_dsp_set_bypass","_aidax_web_dsp_load_model_bytes","_aidax_web_dsp_load_cabinet_bytes","_aidax_web_dsp_process_stereo","_aidax_web_dsp_meter_in","_aidax_web_dsp_meter_out","_aidax_web_dsp_delay_tail_level","_aidax_web_dsp_reverb_tail_level","_aidax_web_dsp_reverb2_tail_level","_aidax_web_dsp_gate_gr_db","_aidax_web_dsp_gate_state","_aidax_web_dsp_model_input_size","_aidax_web_dsp_last_error_ptr","_aidax_web_dsp_last_error_len"]'

echo "==> [1/4] Building & linking aidadx_web_dsp (wasm32-unknown-emscripten, standalone reactor, ${SIMD_SUFFIX})"
RUSTFLAGS="$RUSTFLAGS_EXTRA" cargo build -p aidadx_web_dsp \
  --target wasm32-unknown-emscripten --release --locked

em++ -O3 "${EMXX_SIMD_FLAGS[@]}" \
  target/wasm32-unknown-emscripten/release/libaidadx_web_dsp.a \
  -sSTANDALONE_WASM=1 \
  --no-entry \
  -sEXPORTED_FUNCTIONS="$DSP_EXPORTS" \
  -sALLOW_MEMORY_GROWTH=1 \
  -sERROR_ON_UNDEFINED_SYMBOLS=1 \
  -o "$OUT_DIR/dsp/aidadx_web_dsp.wasm"

echo "==> [2/4] Building aidadx_web (wasm32-unknown-unknown, ${VARIANT}, ${SIMD_SUFFIX})"
if [[ "$VARIANT" == "mod" ]]; then
  RUSTFLAGS="$RUSTFLAGS_EXTRA" cargo build -p aidadx_web \
    --target wasm32-unknown-unknown --release --locked --no-default-features --features mod
else
  RUSTFLAGS="$RUSTFLAGS_EXTRA" cargo build -p aidadx_web \
    --target wasm32-unknown-unknown --release --locked
fi

echo "==> [3/4] Running wasm-bindgen & wasm-opt"
wasm-bindgen --target web --no-typescript --out-dir "$OUT_DIR/pkg" \
  target/wasm32-unknown-unknown/release/aidadx_web.wasm

if command -v wasm-opt >/dev/null 2>&1; then
  run_wasm_opt() {
    local target_file="$1"
    local tmp_file
    tmp_file="$(mktemp "${target_file}.XXXXXX.wasm")"
    if wasm-opt "${WASM_OPT_FLAGS[@]}" -o "$tmp_file" "$target_file"; then
      mv "$tmp_file" "$target_file"
    else
      rm -f "$tmp_file"
      echo "ERROR: wasm-opt failed on $target_file" >&2
      exit 1
    fi
  }
  run_wasm_opt "$OUT_DIR/dsp/aidadx_web_dsp.wasm"
  run_wasm_opt "$OUT_DIR/pkg/aidadx_web_bg.wasm"
else
  echo "WARN: wasm-opt not found on PATH; skipping optimization" >&2
fi

echo "==> [4/4] Staging shell & measuring per-file gzipped bundle size"
cp web/index.html web/app.js web/worklet.js "$OUT_DIR/"

total_raw=0
total_gz=0
printf "%-40s %12s %12s\n" "File" "Raw (B)" "Gzip (B)"
while IFS= read -r -d '' f; do
  rel="${f#"$OUT_DIR"/}"
  raw=$(wc -c < "$f")
  gz=$(gzip -c "$f" | wc -c)
  total_raw=$((total_raw + raw))
  total_gz=$((total_gz + gz))
  printf "%-40s %12d %12d\n" "$rel" "$raw" "$gz"
done < <(find "$OUT_DIR" -type f -print0 | sort -z)

printf "%-40s %12d %12d\n" "TOTAL" "$total_raw" "$total_gz"
echo "Budget: ${MAX_BUNDLE_GZ_BYTES} bytes ($(( MAX_BUNDLE_GZ_BYTES / 1024 )) KiB)"
if (( total_gz > MAX_BUNDLE_GZ_BYTES )); then
  echo "ERROR: Bundle gzipped size (${total_gz} B) exceeds budget (${MAX_BUNDLE_GZ_BYTES} B)!" >&2
  exit 1
fi
