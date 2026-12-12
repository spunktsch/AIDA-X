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

## Design Spec (impeccable) — Adaptive SwiftUI Amp Head (`DESIGN.md`)
Follows root `DESIGN.md` (*"The Acid-Lime Boutique Head"*), `PRODUCT.md`, and `.impeccable/design.json`, adapting structure by SwiftUI `horizontalSizeClass` and orientation rather than scaling a desktop layout:
- [x] Design tokens & adaptive layout rules committed in `DESIGN.md`
- [ ] **Regular / Landscape (`iPad` & `iPhone Landscape`):** Full 4-zone horizontal Amp-Head elevation (Top Telemetry Rail with `IN`/`OUT` meters & `44pt` `FINE-TUNE` button -> Recessed Grille with acid-lime `AX` plate & dual `44pt` `AMP`/`CAB` OLED bays including explicit `LOAD` buttons -> 5-group Brushed Bronze Faceplate `POWER & INPUT | NEURAL | TONE STACK | POWER AMP | MASTER`) respecting safe-area insets.
- [ ] **Compact Portrait (`iPhone Portrait` & narrow AUv3 slots):** Single-screen vertical Amp-Head stack with top safe-area inset clearance and zero horizontal scrolling:
  1. Top bar: `44pt` `AMP ON / BYPASSED` faceted-jewel pill + `44pt` `FINE-TUNE` button
  2. 2-column `IN` / `OUT` tri-color peak meters (`TimelineView` / `CADisplayLink` polling `EngineOutputs::take_meters()`)
  3. Compact acid-lime `AX · AI CRAFTED TONE · AUv3` grille + two-row `AMP` (`.json`) and `CAB` (`.wav`/`.flac`) OLED loader bays (`Row 1`: `>= 44x44 pt` `AMP`/`CAB` bypass, `LOAD` for `UIDocumentPickerViewController`, `<`, and `>` buttons; `Row 2`: full untruncated filename + single-line `SNAPSHOT`/`1-PARAM`/`2-PARAM` or `2-STAGE IR` badge)
  4. Tier 1 (`INPUT & NEURAL / MASTER`): 4-column fluted vector knob row (`INPUT`, conditional `PARAM 1`, conditional `PARAM 2` in canonical `0.00..1.00`, `OUTPUT`, each `>= 60x76 pt` touch target, double-tap reset)
  5. Tier 2 (`TONE STACK & POWER AMP`): `44pt` `EQ: POST/PRE` & `MID: PEAK/BP` pill toggles + 3-column `BASS / MID / TREBLE` row + 2-column `DEPTH / PRESENCE` row
- [ ] **Fine-Tune & Audio Sheet:** Inline drawer when height permits or native SwiftUI `.sheet` (`.presentationDetents([.medium])`) exposing `EQBYPASS`, `DCBLOCKER`, `BASSFREQ`, `MIDFREQ`, `MIDQ`, `TREBLEFREQ`, `ANTIALIASING` (`"Off"` at `0.0`), plus Standalone `AVAudioSession` I/O & buffer controls, supporting Dynamic Type (`SF Pro` + `SF Mono` tabular numerals).

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
