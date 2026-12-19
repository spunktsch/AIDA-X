---
id: TICKET-012
status: review
assignee:
priority: medium
created: 2026-11-01
updated: 2026-12-19
---

# Implement WebAssembly (WASM) target with WebGPU rendering

## Description
Port AIDA-X to the web via WebAssembly so the Rust engine can replace the legacy DPF/Emscripten web build
(`build.yml` → `wasm (standalone)` / `wasm (mod)`).

**Selected strategy (2b — split WASM):**
- **DSP (`crates/aidadx_web_dsp`)**: real C++ RTNeural + `aidadx_core` compiled via `wasm32-unknown-emscripten` (`-fPIC`, `EIGEN_DONT_VECTORIZE=1`), running inside an `AudioWorkletProcessor` with a pure C ABI (`aidax_web_dsp_*`).
- **UI (`crates/aidadx_web`)**: Comp 3 `egui` + `wgpu` (WebGPU + WebGL2 fallback, `woff2` fonts) compiled via `wasm32-unknown-unknown` + `wasm-bindgen`, with `standalone` and `mod` feature variants.

## Acceptance Criteria
- [x] New crates `crates/aidadx_web_dsp` (`wasm32-unknown-emscripten` release: **1.6 MB raw / 0.37 MiB gz**) and `crates/aidadx_web` (`wasm32-unknown-unknown` release: **9.2 MB raw / 4.53 MiB gz**) compile cleanly; `scripts/build-web.sh` packages both + browser shell
- [x] Real C++ RTNeural inference compiles cleanly to WASM via Emscripten (`emsdk 7.0.5`, `-fPIC` in `aidadx_rtneural/build.rs`)
- [x] Audio runs in an `AudioWorklet` (`web/worklet.js`, no `ScriptProcessorNode`), 128-frame stereo quanta, `getUserMedia` input, `MessagePort` parameter/meter/file exchange
- [x] `FileLoader` has a synchronous `wasm32` path without `std::thread` (`crates/aidadx_core/src/pipeline/loader.rs`)
- [x] Comp 3 UI (`aidadx_ui`) renders via `wgpu` (`webgpu` + `webgl` fallback) into `<canvas>` (`web/index.html` + `web/app.js`)
- [x] Drag & drop + file picker for model `.json` and IR `.wav`/`.flac` (passed as byte arrays into `aidadx_web_dsp`)
- [x] `standalone` and `mod` variants (`mod` disables keyboard & mouse-wheel input) + optional `+simd128` flag in `scripts/build-web.sh`
- [x] Bundle ≤ 5 MB gzipped: **4.90 MiB gzip** total (`0.37 + 4.53 MiB`) even before `wasm-opt -O3`
- [ ] Manual browser smoke test in latest 2 versions of Chrome, Firefox, Safari (incl. numerical parity check & COOP/COEP `SharedArrayBuffer` ring if needed)
- [ ] CI job in `.github/workflows/rust.yml` to build & upload web artifacts (follow-up)

## Implementation Notes
- Split-WASM avoids `wasm-bindgen` + `wgpu` conflicts with Emscripten while keeping exact C++ RTNeural DSP parity.
- Native verification passed: `cargo fmt -p aidadx_web_dsp -p aidadx_web`, `cargo clippy -p aidadx_web_dsp -p aidadx_web --all-targets -- -D warnings`, `cargo test -p aidadx_web_dsp -p aidadx_web` (`4 passed`).
- WASM verification passed: `aidadx_web_dsp` (`wasm32-unknown-emscripten --release`), `aidadx_web` (`wasm32-unknown-unknown --release`, plus `--no-default-features --features mod`).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created (#1: integration/rust-core -> main)
- [ ] Merged
