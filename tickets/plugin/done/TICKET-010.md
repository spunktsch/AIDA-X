---
id: TICKET-010
status: done
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-13
---

# Implement cross-platform standalone application

## Description
Build a standalone AIDA-X desktop application with embedded UI window, audio device selection, and file loading. This replaces the current DPF Jack standalone target.

## Acceptance Criteria
- [x] Standalone binary compiles for Windows, macOS, Linux (`AIDA-X`, `AIDA-X.exe`, `AIDA-X.app` via `cargo xtask bundle aidadx_plugin`)
- [x] Embedded egui window with full Comp 3 amp-head UI (reuses `aidadx_ui::backend::WgpuUiBackend` + `AidaUiApp` + `winit 0.30` + `egui-winit 0.30`)
- [x] Audio device enumeration and selection (input/output via `cpal` in `crates/aidadx_plugin/src/standalone/audio_io.rs` and `AidaStandaloneSettingsModal`)
- [x] Buffer size configuration (`64`, `128`, `256`, `512`, `1024` samples via `STANDALONE_BUFFER_SIZES`, UI buttons, and `--buffer-size` CLI flag)
- [x] "Enable Audio Input" button with OS permission handling (Band 2 signal-chain pill + Audio Settings modal + native macOS `AVCaptureDevice` permission check + `Info.plist` `NSMicrophoneUsageDescription` & `Entitlements.plist` `com.apple.security.device.audio-input`)
- [x] File dialog for loading model JSON and IR files (`rfd` native `NSOpenPanel` / `IFileOpenDialog` / XDG Portal in `crates/aidadx_plugin/src/standalone/files.rs`, including sibling directory preset scanning for `<`/`>` steppers)
- [x] Loads default bundled model and IR on startup (`AudioGraph` + background `FileLoader` queuing `FileSource::Default` for model and cabinet IR)
- [x] Window title: `"AIDA-X Standalone v1.2.0"` (`STANDALONE_WINDOW_TITLE`)
- [x] Cross-compiled Windows from Linux (GitHub Actions `windows-x64-gnu` job in `.github/workflows/rust.yml` + static `libstdc++`/`libwinpthread` linkage in `crates/aidadx_rtneural/build.rs`, verified locally with zero external MinGW DLL imports)

## Implementation Notes
- Pure-Rust DSP + UI stack: `aidadx_core::pipeline::AudioGraph` + lock-free `SpscSampleRing` & `AtomicParamBridge` + `GraphReturnGuard` (zero mutexes on the real-time audio callback, while reclaiming `AudioGraph` cleanly across device/buffer-size reconfigurations).
- `xtask/src/main.rs` automatically injects `NSMicrophoneUsageDescription` (`Info.plist`) and `com.apple.security.device.audio-input` (`Entitlements.plist`) into `target/bundled/AIDA-X.app` on macOS builds.
- CLI flags supported on the bundled binary: `--buffer-size <64|128|256|512|1024>`, `--enable-input`, `--model <FILE>`, `--cabinet <FILE>`, `--list-devices`, `--headless-check`, `--version`, `--help`.

## Audit 2026-11-07
Work in worktree `ticket-010-standalone-app` is **uncommitted**: `standalone/` crate (Rust egui/eframe + cpal + rfd UI) calling a C++ DSP engine (`standalone/src/dsp/engine.cpp`) over C FFI, plus edits to CMakeLists.txt, build.yml, src/DistrhoPluginCommon.hpp. Never produced a binary. A duplicate of this ticket in `.kilo/tickets/` had all boxes checked — that was not accurate and was removed. Hybrid C++ engine conflicts with PRD; re-implement on `aidadx_core` once pipeline (TICKET-005) exists.

## Checklist
- [x] Code implemented
- [x] Tests written (`crates/aidadx_plugin/tests/standalone_app.rs` + `xtask` plist unit tests)
- [x] Self-review passed
- [x] PR created (PR #1 `integration/rust-core` -> `main`)
- [x] Merged (into `integration/rust-core`)
