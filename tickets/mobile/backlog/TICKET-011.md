---
id: TICKET-011
status: backlog
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-13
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
- [ ] Touch-optimized UI: larger knobs (`>= 44pt` minimum hit target)
- [ ] Portrait and landscape layout support
- [ ] Built with `cargo-lipo` for universal binary (device + simulator)

## Implementation Notes
- `aidadx_ios` crate wraps `aidadx_core` for iOS audio
- SwiftUI for standalone app and AUv3 view controller: settings view, file picker, main amp-head view as **native SwiftUI** (no embedded egui — see update below)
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

## Design Spec (impeccable, updated 2026-12-13) — Adaptive SwiftUI Comp 3 Amp Head (`DESIGN.md`)
Follows root `DESIGN.md` (*"The Acid-Lime Boutique Head"*), `PRODUCT.md`, `.impeccable/design.json`, and the responsive reference build `docs/ui-preview/index.html`, adapting topology by SwiftUI `horizontalSizeClass` and viewport aspect ratio rather than shrinking a desktop layout:
- [x] Design tokens, Comp 3 desktop (`1440x900`) & mobile portrait (`390x844`) layouts verified in `docs/ui-preview/` and committed in `DESIGN.md`
- [ ] **Regular / Landscape (`iPad` & `iPhone Landscape`):** Full Comp 3 4-zone horizontal Amp-Head elevation respecting safe-area insets:
  1. Top utility bar with `AIDA-X` lockup, `.json` model & `.wav`/`.flac` IR loader slots (`>= 44pt` `<`/`>` steppers & `UIDocumentPickerViewController` folder load buttons), and sample-rate / audio session status
  2. Centered interactive Signal-Chain Node Strip (`IN <dB>` -> `NEURAL AMP` -> `TONE EQ` -> `CAB IR` -> `OUT <dB>`)
  3. Black-tolex amp-head cabinet with original AIDA-X acid-lime low-poly triangle-mosaic upper baffle (`graphics/background.svg` + `ax.svg` + `AIDA DSP · AI CRAFTED TONE`) above the 5-section warm-bronze faceplate (`POWER & INPUT | NEURAL | TONE STACK | POWER AMP | MASTER`)
  4. Bottom `FINE-TUNE` trim bar (`EQ STAGE`, `DC 35 HZ`, `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ALIAS`)
- [ ] **Compact Portrait (`iPhone Portrait` & narrow AUv3 slots, reference `390x844` in `docs/ui-preview/`):** Single-column vertical amp-head stack with top safe-area clearance and zero horizontal scrolling:
  1. Stacked full-width `.json` Neural Model & `.wav`/`.flac` Cabinet IR touch loader slots (`44pt` height, `44x44pt` `<`, `>`, and folder `LOAD` buttons, untruncated readable filenames)
  2. Responsive Signal-Chain Node & `IN`/`OUT` Peak Meter grid (`TimelineView` / `CADisplayLink` polling `EngineOutputs::take_meters()`)
  3. Compact acid-lime triangle-mosaic `AX / AIDA DSP / AI CRAFTED TONE` head baffle card above a 3-column touch faceplate grid (`62pt` cream fluted rotary knobs with `>= 60x92pt` touch targets, faceted green pilot jewel, and `ON/BYP`, `PRE/POST`, `PEAK/BP` chrome toggle switches; double-tap resets to `ParamDescriptor::default`)
  4. Full-width `FINE-TUNE` panel (inline or `.presentationDetents([.medium])` native SwiftUI `.sheet` in height-constrained AUv3 hosts) exposing `EQBYPASS`, `DCBLOCKER`, `BFREQ`, `MFREQ`, `MIDQ`, `TFREQ`, `ANTIALIASING` (`"Off"` at `0.0`), plus Standalone `AVAudioSession` I/O settings (`SF Pro` + `SF Mono` tabular numerals).

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
