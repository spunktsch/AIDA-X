---
id: TICKET-039
status: done
assignee: unassigned
priority: high
created: 2026-12-24
updated: 2026-12-24
---

# Extend `aidadx_ios` C-ABI & AUv3 Bridge for Extended DSP Chain (`24..=75`), Transport & Telemetry

## Description
The existing iOS C-ABI in [`crates/aidadx_ios/src/ffi.rs`](../../../crates/aidadx_ios/src/ffi.rs) and [`aidadx_ios.h`](../../../crates/aidadx_ios/include/aidadx_ios.h) only exposes the legacy 24 parameters (`0..=23`) and basic `IN`/`OUT` peak meters (`AidaIosMeterSnapshot`). Before the compact iOS SwiftUI UI can drive the full signal chain (`GATE`, `AMP`, `EQ`, `CAB`, `DELAY`, `REVERB`, `TUNER`), extend the wait-free Rust C-ABI, C header, Objective-C render kernel, and `AUParameterTree` builder to cover parameters `24..=75`, `TransportContext` / manual tap-tempo BPM, and Gate/Tuner/Delay/Reverb telemetry without introducing allocations, locks, or Swift ARC calls on the CoreAudio render thread.

## Acceptance Criteria
- [x] `aidadx_ios` C-ABI (`ffi.rs` + `include/aidadx_ios.h`) exports all extended parameter descriptors, enum labels, plain/normalized conversions, and formatted display strings for IDs `24..=75`:
  - `GATE` (`24..=34`: `GATE_BYPASS_ID` .. `GATE_LOOKAHEAD_ID`)
  - `TUNER` (`35..=39`: `TUNER_ACTIVE_ID` .. `TUNER_ACCIDENTALS_ID`)
  - `DELAY` (`40..=55`: `DELAY_BYPASS_ID` .. `DELAY_TRAILS_ID`)
  - `REVERB` (`56..=75`: `REVERB_BYPASS_ID` .. `REVERB_TRAILS_ID`)
- [x] Wait-free atomic parameter bridge (`AtomicIosParams` or parallel extended atomic array) delivers `24..=75` updates from `AUParameterTree` / SwiftUI to the render thread with zero mutexes and zero heap allocations; `save_state_json` / `load_state_json` persist and restore `0..=75` with full backward compatibility for legacy `0..=23` JSON states.
- [x] `TransportContext` (`tempo_bpm`, `is_playing`) is forwarded from AUv3 `musicalContextBlock` inside `AidaRealtimeKernel.m` (zero-alloc) and from Standalone manual Tap-Tempo BPM via a dedicated C-ABI setter (e.g. `aidadx_ios_graph_set_transport` / `aidadx_ios_graph_set_manual_bpm`).
- [x] Extended 60 fps UI telemetry struct / polling API exposes lock-free readings from `EngineOutputs`:
  - `AtomicGateTelemetry` / `GateTelemetrySnapshot` (key level, GR dB, open/closed/hold state)
  - `AtomicTunerTelemetry` / `TunerTelemetrySnapshot` (detected Hz, MIDI note, cents offset, lock/valid flag)
  - `delay_tail_level()` and `reverb_tail_level()` for trails/activity indicators
- [x] `AidaParameterTreeBuilder.swift` builds `AUParameterTree` dynamically from Rust descriptors (zero duplicated parameter tables, ranges, defaults, or enum strings in Swift) with proper groups/address ranges for `0..=75`.
- [x] Host latency reporting updates cleanly when `GATE_LOOKAHEAD_ID` (`34`) toggles `1.5 ms` lookahead (`AidaAudioUnit.latency`).
- [x] Rust unit tests cover descriptor completeness, enum labels, atomic round-trip, state JSON backward compatibility, telemetry polling, and zero-alloc `process_stereo` with extended chain active.

## Implementation Notes
- Existing files to extend:
  - [`crates/aidadx_ios/src/ffi.rs`](../../../crates/aidadx_ios/src/ffi.rs)
  - [`crates/aidadx_ios/include/aidadx_ios.h`](../../../crates/aidadx_ios/include/aidadx_ios.h)
  - [`ios/AidaX/Shared/Bridging/AidaRealtimeKernel.h`](../../../ios/AidaX/Shared/Bridging/AidaRealtimeKernel.h)
  - [`ios/AidaX/Shared/Bridging/AidaRealtimeKernel.m`](../../../ios/AidaX/Shared/Bridging/AidaRealtimeKernel.m)
  - [`ios/AidaX/Shared/Audio/AidaParameterTreeBuilder.swift`](../../../ios/AidaX/Shared/Audio/AidaParameterTreeBuilder.swift)
  - [`ios/AidaX/Shared/Audio/AidaAudioUnit.swift`](../../../ios/AidaX/Shared/Audio/AidaAudioUnit.swift)
- Reference core APIs:
  - `crates/aidadx_core/src/pipeline/{gate,tuner,delay,reverb,outputs,graph}.rs`
  - PRDs: [`PRD-GATE.md`](../../../docs/prds/PRD-GATE.md), [`PRD-TUNER.md`](../../../docs/prds/PRD-TUNER.md), [`PRD-DELAY.md`](../../../docs/prds/PRD-DELAY.md), [`PRD-REVERB.md`](../../../docs/prds/PRD-REVERB.md)
- Keep `ParameterIndex` (`0..=23`) unchanged so legacy hosts and AUv3 presets keep exact parameter addresses.
- Added `set_tuner_tap(tap: TunerTap)` on `AidaEngine` and `AudioGraph` so `AidaIosGraph` drains raw DI samples via its own off-RT `Mutex<IosTunerPoller>` without touching `UnsafeCell<RealtimeRenderState>` concurrently with the render thread.
- Verified on Linux devbox:
  - `cargo test -p aidadx_ios --locked` -> `9/9` passed (`ffi_no_alloc`, `ios_assets`, `ios_ffi` incl. C11/C++17 `clang` header check, `ios_project_integrity`).
  - `cargo clippy -p aidadx_ios --all-targets --no-deps --locked -- -D warnings` -> exit 0.
  - `cargo test -p aidadx_core --lib --locked -- tuner` -> `12/12` passed.
- Note: Xcode / iOS Simulator compilation of `AidaRealtimeKernel.m`, `AidaParameterTreeBuilder.swift`, and `AidaAudioUnit.swift` remains to be verified in macOS CI / Xcode.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [x] Merged (PR #28, `1f5d617`)
