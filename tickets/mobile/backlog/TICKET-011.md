---
id: TICKET-011
status: backlog
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-12
---

# Implement iOS AUv3 plugin wrapper and standalone app

## Description
Create the iOS deployment targets: an AUv3 plugin for use in hosts like Cubasis/GarageBand, and a standalone app for direct guitar input processing.

## Acceptance Criteria
- [ ] iOS AUv3 plugin (`.appex`) compiles for device (arm64)
- [ ] iOS standalone app (`.ipa`) with SwiftUI interface
- [ ] Audio session management (input enable, category: PlayAndRecord)
- [ ] Low-latency audio processing (< 10ms round-trip on iPhone)
- [ ] Model and IR loading via `UIDocumentPickerViewController`
- [ ] Touch-optimized UI: larger knobs (44pt minimum hit target)
- [ ] Portrait and landscape layout support
- [ ] Built with `cargo-lipo` for universal binary (device + simulator)

## Implementation Notes
- `aidadx_ios` crate wraps `aidadx_core` for iOS audio
- SwiftUI for standalone app: settings view, file picker, main pedalboard view as **native SwiftUI** (no embedded egui — see update below)
- AUv3 requires `AudioComponent` registration in Info.plist
- Metal acceleration via `candle/metal` feature flag for GPU inference
- Current `Info.plist` from C++ project must be ported to Xcode project

## Audit 2026-11-07
Worktree `ticket-011-ios-auv3` was created but contains no work. Blocked on aidadx_core pipeline + aidadx_plugin.

## Update 2026-12-12 — Unblocked by TICKET-005, native SwiftUI
TICKET-005 (done) provides `aidadx_core::pipeline` without `nih_plug`, so the iOS targets can build on it directly.
- Audio: `AUAudioUnit` render block calls `AudioGraph::process_stereo()` via a thin C-ABI in `aidadx_ios` (`cbindgen` header). `AudioGraph` lives on the audio thread; the UI never holds `&mut`.
- Parameters: generate the `AUParameterTree` from `PARAMETERS` (`ParamDescriptor`: symbol, name, unit, min/max/default, enum labels). Parameter changes reach the engine through a lock-free queue/atomics, not direct calls.
- Meters: poll `EngineOutputs::take_meters()` at display rate (CADisplayLink / `TimelineView`) and paint `MeterReading` from `MeterBallistics`.
- Files: `UIDocumentPicker` → `load_model()` / `load_cabinet()` with `FileSource`; persist via `fullState` under `json` / `cabinet` keys (backward compatible with desktop state).
- UI: SwiftUI views hosted in the AUv3 via `UIHostingController` (`AUViewController`), same views reused in the standalone app.

Additional acceptance criteria:
- [ ] C-ABI (`aidadx_ios`) exposes: create/destroy graph, prepare, process (stereo), set parameter, read meters/`ModelInputSize`, load model/cabinet, get/set state
- [ ] `AUParameterTree` generated from `aidadx_core::pipeline::PARAMETERS` (no duplicated tables in Swift)
- [ ] No allocations/locks in the render block (reuse `pipeline_no_alloc` approach for the FFI path)

## Design Input (impeccable) — pending
The SwiftUI layout follows the impeccable iOS UI proposal. Once committed under `docs/design/` (see TICKET-006):
- [ ] Screens/components mapped to SwiftUI views (pedalboard, file browser, settings)
- [ ] Design tokens shared with the desktop egui UI (TICKET-007)
- [ ] Portrait/landscape layouts and 44pt touch targets verified against the design

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
