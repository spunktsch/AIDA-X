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
- **DSP (`crates/aidadx_web_dsp`)**: real C++ RTNeural + `aidadx_core` compiled as a `staticlib` via `wasm32-unknown-emscripten` (`-fPIC`, `EIGEN_DONT_VECTORIZE=1`) and linked standalone via `em++ -sSTANDALONE_WASM=1 --no-entry`, running inside an `AudioWorkletProcessor` with a pure C ABI (`aidax_web_dsp_*`).
- **UI (`crates/aidadx_web`)**: Comp 3 `egui` + `wgpu` (WebGPU + WebGL2 fallback; unused `woff2` feature removed) compiled via `wasm32-unknown-unknown` + `wasm-bindgen`, with `standalone` and `mod` feature variants.

## Acceptance Criteria
- [x] New crates `crates/aidadx_web_dsp` (`wasm32-unknown-emscripten` standalone reactor release: **1.37 MB raw / 432 KB gz** post-`wasm-opt`) and `crates/aidadx_web` (`wasm32-unknown-unknown` release: **7.48 MB raw / 4.40 MB gz** post-`wasm-opt`) compile cleanly; `scripts/build-web.sh` packages both + browser shell
- [x] Real C++ RTNeural inference compiles cleanly to standalone WASM via Emscripten (`emsdk 7.0.5`, `-fPIC` in `aidadx_rtneural/build.rs`), linked with `em++ -sSTANDALONE_WASM=1 --no-entry` (exports `memory`, `_initialize`, and all 17 `aidax_web_dsp_*` symbols; 10 minimal imports, zero `_Z*` C++ or `GOT.*` imports)
- [x] Audio runs in an `AudioWorklet` (`web/worklet.js`, no `ScriptProcessorNode`), 128-frame stereo quanta (plus arbitrary block sizes), `getUserMedia` input, `MessagePort` parameter/meter/file exchange (no `TextDecoder` in `AudioWorkletGlobalScope`, cached `Float32Array` views, pre-ready message queueing)
- [x] `FileLoader` has a synchronous `wasm32` path without `std::thread` (`crates/aidadx_core/src/pipeline/loader.rs`)
- [x] Comp 3 UI (`aidadx_ui`) renders via `wgpu` (`webgpu` + `webgl` fallback) into `<canvas>` (`web/index.html` + `web/app.js`)
- [x] Drag & drop + file picker for model `.json` and IR `.wav`/`.flac` (passed as byte arrays into `aidadx_web_dsp`, queued if loaded before worklet is ready, status updated only after worklet confirms `loaded`)
- [x] `standalone` and `mod` variants (`mod` disables keyboard & mouse-wheel input) + optional `+simd128` flag in `scripts/build-web.sh`
- [x] Bundle ≤ 5 MiB gzipped (`5,242,880 B`): **4.62 MiB gzip** total post-`wasm-opt -O3` (`432,446 B` DSP + `4,404,654 B` UI + `6,637 B` shell = `4,843,737 B`, excluding `wasm-bindgen`-generated `pkg/aidadx_web.js`)
- [ ] Manual browser smoke test & numerical parity checklist:
  - [ ] Chrome (latest 2 versions): WebGPU path (`navigator.gpu`) + Start/Stop Audio + `getUserMedia`
  - [ ] Firefox (latest 2 versions): WebGL2 fallback + `AudioWorklet` startup
  - [ ] Safari (latest 2 versions): `AudioContext.resume()` after user gesture + mic permission retry after denial
  - [ ] Drag & drop + file picker for `.json` model and `.wav`/`.flac` IR (incl. re-picking the same file and corrupt file error display)
  - [ ] Verify `mod` variant disables keyboard (`Shift`) & mouse-wheel input
  - [ ] Numerical parity check vs native RTNeural on `files/tw40_california_clean_deerinkstudios.json` (`max abs error <= 1e-4`)
  - *(Note: COOP/COEP cross-origin isolation headers are **not** required currently because `SharedArrayBuffer` / `Atomics` are not used — `MessagePort` transferables work without them.)*
- [x] CI job in `.github/workflows/rust.yml` (`web (standalone)` / `web (mod)`) to build, check `cargo fmt`, enforce 5 MiB per-file gzip budget, and upload `AIDA-X-web-*.zip` + `.sha256` artifacts

## Implementation Notes
- **Toolchain versions verified:** `emsdk 7.0.5`, `wasm-opt version 134`, `wasm-bindgen 0.2.130` (pinned in `Cargo.lock` & CI lockfile guard).
- **Standalone DSP linking fix:** `aidadx_web_dsp` changed from `cdylib` (which emitted an uninstantiable Emscripten `SIDE_MODULE` with 927 imports and no exported `memory`) to `staticlib` + `em++ -O3 -sSTANDALONE_WASM=1 --no-entry -sEXPORTED_FUNCTIONS=... -sALLOW_MEMORY_GROWTH=1 -sERROR_ON_UNDEFINED_SYMBOLS=1`. Resulting module has 10 minimal imports (`env.{emscripten_notify_memory_growth, _Unwind_RaiseException, __syscall_getcwd}` and `wasi_snapshot_preview1.{fd_write, fd_read, fd_close, fd_seek, environ_sizes_get, environ_get, random_get}`), exports `memory`, `_initialize`, and all 17 `aidax_web_dsp_*` functions.
- **Exact verified sizes (per-file gzip):**
  - `aidadx_web_dsp.wasm`: `1,370,389 B` raw / `436,065 B` gz (pre-opt) → `1,370,121 B` raw / `432,446 B` gz (post-`wasm-opt -O3`)
  - `aidadx_web.wasm` (unused `woff2` feature removed, saved ~130 KiB gz): `9,440,624 B` raw / `4,615,352 B` gz (pre-opt) → `7,475,973 B` raw / `4,404,654 B` gz (post-`wasm-opt -O3`)
  - Shell (`web/index.html`, `web/app.js`, `web/worklet.js`): `2,606 + 9,361 + 9,836 = 21,803 B` raw / `1,134 + 2,898 + 2,605 = 6,637 B` gz
  - Total (excl. `wasm-bindgen` JS glue): `4,843,737 B` gz (**4.62 MiB**, `399,143 B` below 5 MiB budget)
- **Verification run:**
  - `cargo fmt -p aidadx_web_dsp -p aidadx_web -- --check` — passed
  - `cargo clippy -p aidadx_web_dsp -p aidadx_web --all-targets -- -D warnings` — passed
  - `cargo test -p aidadx_web_dsp -p aidadx_web` — `4 passed`
  - `aidadx_web_dsp` (`wasm32-unknown-emscripten --release`) + `em++` standalone link + `wasm-opt -O3` — passed
  - `aidadx_web` (`wasm32-unknown-unknown --release`, `standalone` & `mod`) + `wasm-opt -O3` — passed
  - Node.js sandbox executing `web/worklet.js` (with NO `TextDecoder` in scope) against `aidadx_web_dsp.opt.wasm` — passed (`ready`, 128-frame stereo sine RMS `0.2224`, 64-frame block, `bypass`, `param`, real `tw40_california_clean_deerinkstudios.json` load, invalid JSON `errorBytes` decode).
  - `wasm-bindgen-cli 0.2.130` is not installed locally in this environment; CI installs and verifies `wasm-bindgen 0.2.130` against `Cargo.lock`.
  - `.github/workflows/rust.yml` YAML validation, `bash -n scripts/build-web.sh`, and `node --check web/worklet.js web/app.js` — passed.
- **Note on `release` job:** `web` job is intentionally not added to `release.needs` until its first green CI run verifies the job end-to-end.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created (#1: integration/rust-core -> main)
- [ ] Merged
