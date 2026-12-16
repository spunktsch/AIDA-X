---
id: TICKET-012
status: backlog
assignee:
priority: medium
created: 2026-11-01
updated: 2026-12-16
---

# Implement WebAssembly (WASM) target with WebGPU rendering

## Description
Port AIDA-X to the web via WebAssembly so the Rust engine can replace the legacy DPF/Emscripten web build
(`build.yml` → `wasm (standalone)` / `wasm (mod)`). The Comp 3 `egui` UI from `aidadx_ui` renders through
`wgpu` (WebGPU, WebGL2 fallback) into a browser canvas; audio runs in an `AudioWorklet` driving
`aidadx_core::pipeline::AidaEngine`.

## Current State (2026-12-16, `integration/rust-core`)
Prerequisites that are already done: `TICKET-005` (engine/params in `aidadx_core::pipeline`), `TICKET-006`/`007`
(Comp 3 UI in `aidadx_ui`), `TICKET-010` (desktop standalone with `cpal` + `winit`).

Probed with `cargo check --target wasm32-unknown-unknown`:

| Crate / features | Result |
|---|---|
| `aidadx_core --no-default-features` | ✅ compiles (no neural inference) |
| `aidadx_core --no-default-features --features candle` | ❌ `getrandom 0.3` needs `wasm_js` cfg + feature |
| `aidadx_core` (default `rtneural`) | ❌ C++ RTNeural shim needs Emscripten/wasi-sdk clang, not plain `cc` |
| `aidadx_ui` (default `gpu`) | ✅ compiles (`egui 0.30`, `egui-wgpu 0.30`, `wgpu 23`) |

Known runtime blockers:
- `aidadx_core::pipeline::loader::FileLoader` spawns a `std::thread` (panics on `wasm32-unknown-unknown`);
  `handoff.rs` also uses `std::thread::spawn`.
- No filesystem: models/IRs must arrive as byte arrays (drag & drop / `<input type=file>` / fetch).
- No WASM crate, bundling step, or CI job exists yet.

## Acceptance Criteria
- [ ] New crate `crates/aidadx_web` (`cdylib`, `wasm-bindgen`) builds with
      `cargo build -p aidadx_web --target wasm32-unknown-unknown --release` and is bundled by
      `cargo xtask bundle-web` (wasm-bindgen + `wasm-opt -O3`, HTML/JS shell, brotli/gzip)
- [ ] Neural inference works in WASM via one of: (a) pure-Rust LSTM/GRU path in `aidadx_core`
      (preferred, no C++ toolchain), (b) RTNeural via Emscripten (`wasm32-unknown-emscripten`), or
      (c) `candle` with `getrandom` `wasm_js`; output matches native RTNeural within 1e-4 on the bundled
      `tw40_california_clean_deerinkstudios.json` test vector
- [ ] Audio runs in an `AudioWorklet` (no `ScriptProcessorNode`), 128-frame quanta, stereo out,
      mic/line input via `getUserMedia`; parameters/meters exchanged lock-free (SharedArrayBuffer ring
      when cross-origin isolated, `postMessage` fallback otherwise)
- [ ] `FileLoader` gets a wasm path without `std::thread` (synchronous decode on the control side or a
      Web Worker), then hands off to the engine exactly like native
- [ ] Comp 3 UI (`aidadx_ui`) renders in a `<canvas>` via `wgpu` WebGPU; falls back to WebGL2
      (`wgpu` `webgl` feature) when `navigator.gpu` is unavailable
- [ ] Drag & drop + file picker for model `.json` and IR `.wav`/`.flac`; same model/IR formats as
      desktop (AGENTS.md backward-compat rule)
- [ ] Parity with the legacy web build: `standalone` and `mod` variants (MOD: no keyboard / mouse-wheel
      input), SIMD (`+simd128`) and non-SIMD builds
- [ ] Bundle ≤ 5 MB gzipped (wasm + JS + embedded fonts/plates; use `aidadx_ui/woff2`)
- [ ] Works in latest 2 versions of Chrome, Firefox, Safari (manual smoke test checklist in ticket)
- [ ] CI: `rust.yml` job builds both variants, checks size budget, uploads artifact; release job
      publishes them next to the legacy `build.yml` wasm zips

## Implementation Notes
- Legacy reference: `build.yml` `wasm` job (Emscripten 3.1.27, `make -C src/standalone`,
  `MOD_BUILD=true|false`, `-msimd128` vs `NOSIMD=true`, `PUGL_WASM_NO_KEYBOARD_INPUT`,
  `PUGL_WASM_NO_MOUSEWHEEL_INPUT`, brotli-packed output).
- `aidadx_rtneural/build.rs` already sets `EIGEN_DONT_VECTORIZE=1` for `wasm32`, but `cc` cannot target
  `wasm32-unknown-unknown` for C++ with libstdc++ — option (b) means switching the whole web build to
  `wasm32-unknown-emscripten`, which complicates `wasm-bindgen`/`wgpu`. Option (a) keeps one toolchain.
- `cpal`'s `webaudio` backend schedules buffers on the main thread (high latency, glitches under UI load);
  prefer a dedicated `AudioWorkletProcessor` that instantiates the wasm module itself.
- SharedArrayBuffer requires COOP/COEP headers (`Cross-Origin-Opener-Policy: same-origin`,
  `Cross-Origin-Embedder-Policy: require-corp`); the MOD web UI host must be checked for these.
- `wgpu 23` on web: enable `webgpu` + `webgl` features; surface from `HtmlCanvasElement`; frame loop via
  `requestAnimationFrame` (egui `eframe` web runner is an option but adds size).
- Persist last model/IR + params in `localStorage`/IndexedDB using the existing state schema.

## Dependencies
- Optional: `TICKET-025` (CI matrix work) for the release wiring.
- Decision needed before start: inference strategy (a/b/c above).

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
