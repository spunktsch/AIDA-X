---
id: TICKET-011
status: done
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-14
---

# Implement iOS AUv3 plugin wrapper and standalone app

## Description
Create the iOS deployment targets: an AUv3 plugin for use in hosts like Cubasis/GarageBand, and a standalone app for direct guitar input processing.

## Acceptance Criteria
- [x] iOS AUv3 plugin (`.appex`) compiles for device (`arm64` via `ios/AidaX/project.yml` -> `AidaXAUv3.appex` embedded in `AIDA-X.app/PlugIns/`, automated by `scripts/build-ios.sh` & `.github/workflows/rust.yml` `ios` job)
- [x] iOS standalone app (`.ipa`) with SwiftUI interface (`AidaXApp` -> `dist/AIDA-X-ios-arm64.ipa`)
- [x] Audio session management (input enable, category: `.playAndRecord` with `AVAudioApplication.requestRecordPermission`, route/interruption observers in `AidaStandaloneAudioManager.swift`)
- [x] Low-latency audio processing (`< 10ms` round-trip target via `setPreferredIOBufferDuration` `64 / 128 / 256 / 512` frames @ `48 kHz` — `128` frames = `~5.3 ms` buffer round-trip + pure-C `AidaRealtimeKernel.m` render block + NEON SIMD `rtneural`)
- [x] Model and IR loading via `UIDocumentPickerViewController` (`AidaDocumentPicker.swift`, copying `.json` models and `.wav`/`.flac` IRs into shared App Group `group.cc.aidadsp.rt-neural-loader` + `<`/`>` sibling preset stepping)
- [x] Touch-optimized UI: larger knobs (`62pt` 3D cream rotary knobs with `>= 64x92pt` hit targets; `>= 44x44pt` on all switches, file steppers, `LOAD` buttons, and stage pills in `AidaTouchWidgets.swift`)
- [x] Portrait and landscape layout support (`AidaAmpHeadView.swift` + `UISupportedInterfaceOrientations` in `AidaXApp/Info.plist`)
- [x] Built with `cargo-lipo` for universal binary (`scripts/build-ios.sh` builds fat `target/universal/release/libaidadx_ios.a` for `aarch64-apple-ios` + `x86_64-apple-ios` alongside modern Xcode 16 `AidaXFFI.xcframework` for `ios-arm64` device + `ios-arm64_x86_64-simulator`)

## Implementation Notes
- `crates/aidadx_ios` (`staticlib` + `rlib`) wraps `aidadx_core::pipeline::AudioGraph` behind a strict lock-free C-ABI (`crates/aidadx_ios/src/ffi.rs`, `crates/aidadx_ios/include/aidadx_ios.h`).
- Pure-C/Objective-C `AidaRealtimeKernel.m` implements `AUInternalRenderBlock` so the CoreAudio real-time thread executes zero Swift closures, zero ARC retains, zero locks, and zero allocations.
- `AidaXApp/Info.plist` ports `utils/Info.plist` (`cc.aidadsp.rt-neural-loader`, `NSMicrophoneUsageDescription`), while `AidaXAUv3/Info.plist` registers `AudioComponents` (`aufx` / `aida` / `AIDA`, version `66048` = `1.2.0`).

## Audit 2026-11-07
Worktree `ticket-011-ios-auv3` was created but contains no work. Blocked on aidadx_core pipeline + aidadx_plugin.

## Update 2026-12-12 — Unblocked by TICKET-005, native SwiftUI
TICKET-005 (done) provides `aidadx_core::pipeline` without `nih_plug`, so the iOS targets can build on it directly.
- Audio: `AUAudioUnit` render block calls `AudioGraph::process_stereo()` via a thin C-ABI in `aidadx_ios` (`include/aidadx_ios.h`). `AudioGraph` lives on the audio thread; the UI never holds `&mut`.
- Parameters: generate the `AUParameterTree` from `PARAMETERS` (`ParamDescriptor`: symbol, name, unit, min/max/default, enum labels). Parameter changes reach the engine through a lock-free queue/atomics, not direct calls.
- Meters: poll `EngineOutputs::take_meters()` at display rate (`60 fps` timer) and paint `MeterReading` from `MeterBallistics`.
- Files: `UIDocumentPicker` -> `load_model()` / `load_cabinet()` with `FileSource`; persist via `fullState` under `json` / `cabinet` keys (backward compatible with desktop state).
- UI: SwiftUI views hosted in the AUv3 via `UIHostingController` (`AUViewController`), same views reused in the standalone app.

Additional acceptance criteria:
- [x] C-ABI (`aidadx_ios`) exposes: create/destroy graph, prepare, process (stereo), set parameter, read meters/`ModelInputSize`, load model/cabinet, get/set state
- [x] `AUParameterTree` generated from `aidadx_core::pipeline::PARAMETERS` (no duplicated tables in Swift — `AidaParameterTreeBuilder.swift`)
- [x] No allocations/locks in the render block (`crates/aidadx_ios/tests/ffi_no_alloc.rs` `CountingAllocator` proof: `0` allocs, `0` frees)

## Design Spec (impeccable, updated 2026-12-13) — Adaptive SwiftUI Comp 3 Amp Head (`DESIGN.md`)
Follows root `DESIGN.md` (*"The Acid-Lime Boutique Head"*), `PRODUCT.md`, `.impeccable/design.json`, and the responsive reference build `docs/ui-preview/index.html`, adapting topology by SwiftUI `horizontalSizeClass` and viewport aspect ratio rather than shrinking a desktop layout:
- [x] Design tokens, Comp 3 desktop (`1440x900`) & mobile portrait (`390x844`) layouts verified in `docs/ui-preview/` and committed in `DESIGN.md`
- [x] **Regular / Landscape (`iPad` & `iPhone Landscape`):** Full Comp 3 4-zone horizontal Amp-Head elevation respecting safe-area insets
- [x] **Compact Portrait (`iPhone Portrait` & narrow AUv3 slots, reference `390x844` in `docs/ui-preview/`):** Single-column vertical amp-head stack with top safe-area clearance, `>= 44pt` touch targets, double-tap default reset, `ModelInputSize` locking, and `.presentationDetents([.medium, .large])` `.sheet` support

## Checklist
- [x] Code implemented
- [x] Tests written (`ios_ffi.rs`, `ffi_no_alloc.rs`, `ios_project_integrity.rs`, `ios_assets.rs`)
- [x] Self-review passed
- [x] PR created (PR #1 `integration/rust-core` -> `main`)
- [x] Merged (into `integration/rust-core`)
