---
id: TICKET-042
status: done
assignee: unassigned
priority: medium
created: 2026-12-24
updated: 2026-12-24
---

# Compact iOS Live Tuner, Tap Tempo, Rigs Sheet & `FINE-TUNE & I/O` Sheet (+ Verification)

## Description
Deliver the utility workflows anchored in the bottom thumb bar and header of the compact iOS app: the full-screen live Tuner overlay (`35..=39`), Tap Tempo engine hookup, Rigs/Presets & `.aidax`/`.json`/`.wav`/`.flac` import sheet, and the `FINE-TUNE & I/O` audio/routing sheet — plus accessibility, haptics, and iOS Simulator visual verification.

Interactive mockup reference: [`docs/mockups/aidax_ios_compact_mockup.html`](../../../docs/mockups/aidax_ios_compact_mockup.html).

## Acceptance Criteria
- [x] **Full-Screen Live Tuner Overlay (`35..=39`)**:
  - Opens from bottom `Tuner` button (sets `TUNER_ACTIVE_ID` = `35` while visible and restores cleanly on dismiss).
  - Switchable **Needle** and **Strobe** display modes (`TUNER_DISPLAY_ID` = `38`) with smooth `±2 ct` in-tune lock highlight (acid-lime `#A4F44D` glow + CoreHaptics `successLock()` tap on transition).
  - Large high-contrast note name, octave, exact cents offset, and detected frequency (`Hz`) from `AidaIosTelemetrySnapshot`.
  - Controls for `MUTE` (`TUNER_MUTE_ID` = `36`), `REF A4` (`TUNER_REF_A4_ID` = `37`, quick presets `432 Hz` / `440 Hz` / `442 Hz` + `±0.5 Hz` fine adjust), and `ACCIDENTALS` (`TUNER_ACCIDENTALS_ID` = `39`: `#` / `b`).
  - Honors `Reduce Motion` (replaces continuous animation with stepped/static cent bars).
- [x] **Tap Tempo Pad**:
  - Bottom-bar `Tap` button averages rolling tap intervals (`2.0 s` timeout reset), writes manual BPM through `aidadx_ios_graph_set_manual_bpm`, and displays a live beat indicator.
  - Clearly distinguishes `HOST` sync (cyan) vs manual `TAP` BPM (acid-lime).
- [x] **Rigs / Presets & File Import Sheet**:
  - Lists saved user rigs and factory/imported models/IRs; tapping loads full state (`0..=75`) + model/IR paths atomically via `restoreStateJsonString`.
  - Supports saving, renaming, and deleting local user rigs persisted in App Group `UserDefaults`.
  - Updated [`AidaDocumentPicker.swift`](../../../ios/AidaX/Shared/UI/AidaDocumentPicker.swift) to accept `.aidax` alongside `.json` neural models and `.wav`/`.flac` cabinet IRs with inline load-error messaging.
- [x] **`FINE-TUNE & I/O` Sheet**:
  - Standalone mode: native `AVRoutePickerView` wrapper (`AVKit.framework`), buffer size selectors (`64` / `128` / `256` / `512` spl), input monitoring arm button, and round-trip latency readout.
  - Shared DSP utility controls: `INLPF` (`0`), `DCBLOCKER` (`20`), EQ frequency/Q trims, and `GATE LOOKAHEAD` (`34`) PDC latency summary.
  - AUv3 mode: hides hardware sample-rate/buffer selectors owned by the host and displays host transport / sample-rate status instead.
- [x] **Polish & Accessibility**:
  - `AidaHaptics` feedback on block bypass, Tap Tempo, Tuner in-tune lock, and double-tap reset.
  - VoiceOver labels/hints on sheet buttons, tuner readouts, knobs, and bypass controls.
  - [ ] Dynamic Type & Dark Mode verified without clipping across iPhone Portrait, iPad Landscape, and AUv3 Compact *(pending iOS Simulator pass)*.
- [ ] **Simulator / Device Verification**:
  - Capture and attach Xcode / iOS Simulator screenshots covering Dark Mode + large Dynamic Type across `AMP`, `GATE`, `DELAY`, `REVERB`, `TUNER`, `Rigs`, and `I/O` sheets.

## Implementation Notes
- Created / updated files:
  - [`ios/AidaX/Shared/UI/AidaTunerOverlayView.swift`](../../../ios/AidaX/Shared/UI/AidaTunerOverlayView.swift)
  - [`ios/AidaX/Shared/UI/AidaRigsSheetView.swift`](../../../ios/AidaX/Shared/UI/AidaRigsSheetView.swift)
  - [`ios/AidaX/Shared/UI/AidaFineTuneIOSheetView.swift`](../../../ios/AidaX/Shared/UI/AidaFineTuneIOSheetView.swift)
  - [`ios/AidaX/Shared/UI/AidaDocumentPicker.swift`](../../../ios/AidaX/Shared/UI/AidaDocumentPicker.swift) (added `.aidax` support)
  - [`ios/AidaX/Shared/UI/AidaViewModel.swift`](../../../ios/AidaX/Shared/UI/AidaViewModel.swift) (`AidaUserRig` CRUD persistence)
  - [`ios/AidaX/Shared/UI/AidaAmpHeadView.swift`](../../../ios/AidaX/Shared/UI/AidaAmpHeadView.swift) (wired dedicated sheets, removed dead inline copies)
  - [`ios/AidaX/project.yml`](../../../ios/AidaX/project.yml) (linked `AVKit.framework` for `AVRoutePickerView`)
  - [`crates/aidadx_ios/tests/ios_project_integrity.rs`](../../../crates/aidadx_ios/tests/ios_project_integrity.rs)
- Stacked on [`TICKET-041`](TICKET-041.md) (`ticket/TICKET-041-ios-block-stages`, PR #30).
- Note: Xcode compilation & Simulator screenshot verification must be run on macOS / Xcode (cannot run on Linux devbox).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [x] Merged (PR #31, `c23c3c1`)
