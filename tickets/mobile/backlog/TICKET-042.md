---
id: TICKET-042
status: backlog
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
- [ ] **Full-Screen Live Tuner Overlay (`35..=39`)**:
  - Opens from bottom `Tuner` button (sets `TUNER_ACTIVE_ID` = `35` while visible and restores cleanly on dismiss).
  - Switchable **Needle** and **Strobe** display modes (`TUNER_DISPLAY_ID` = `38`) with smooth `±2 ct` in-tune lock highlight (acid-lime `#A4F44D` glow + subtle CoreHaptics lock tap).
  - Large high-contrast note name, octave, exact cents offset, and detected frequency (`Hz`) from `TunerTelemetrySnapshot`.
  - Controls for `MUTE` (`TUNER_MUTE_ID` = `36`, silences output safely), `REF A4` (`TUNER_REF_A4_ID` = `37`, quick presets `432 Hz` / `440 Hz` / `442 Hz` + fine adjust), and `ACCIDENTALS` (`TUNER_ACCIDENTALS_ID` = `39`: `#` / `b`).
  - Honors `Reduce Motion` (replaces continuous strobe sweep with stepped/static cent bars).
- [ ] **Tap Tempo Pad**:
  - Bottom-bar `Tap` button averages rolling tap intervals (with sensible timeout reset, e.g. `2.0 s`), writes manual BPM through the `TICKET-039` C-ABI setter, and pulses a beat LED synced to the active Delay rate.
  - Clearly distinguishes `HOST` sync (in AUv3 when DAW transport is running) vs manual `TAP` BPM (Standalone or stopped host).
- [ ] **Rigs / Presets & File Import Sheet**:
  - Lists saved user rigs and factory/bundled starting rigs; tapping loads full state (`0..=75`) + model/IR paths atomically.
  - Supports saving, renaming, and deleting local user rigs.
  - Integrates [`AidaDocumentPicker.swift`](../../../ios/AidaX/Shared/UI/AidaDocumentPicker.swift) for importing `.aidax`, `.json` neural models, and `.wav`/`.flac` cabinet IRs with security-scoped bookmark handling and inline load-error messaging (never silent failure).
- [ ] **`FINE-TUNE & I/O` Sheet**:
  - Standalone mode: `AVAudioSession` input/output route picker (`AVRoutePickerView` / interface list), sample rate & buffer size selectors (e.g. `64` / `128` / `256` spl), input monitoring arm status, and measured round-trip latency readout.
  - Shared DSP utility controls: `INLPF` (`0`), `DCBLOCKER` (`20`), and `GATE LOOKAHEAD` (`34`) latency summary.
  - AUv3 mode: hides hardware sample-rate/buffer selectors that belong to the host and shows host transport / sample-rate status instead.
- [ ] **Polish & Accessibility**:
  - CoreHaptics feedback on block bypass, Tap Tempo, Tuner in-tune lock, and double-tap reset (guarded safely on devices without haptics).
  - Full VoiceOver labels/hints on sheet buttons, tuner readouts, and bypass controls.
  - Dynamic Type & Dark Mode verified without clipping across iPhone Portrait, iPad Landscape, and AUv3 Compact.
- [ ] **Simulator / Device Verification**:
  - Capture and attach Xcode / iOS Simulator screenshots covering Dark Mode + large Dynamic Type across `AMP`, `GATE`, `DELAY`, `REVERB`, `TUNER`, `Rigs`, and `I/O` sheets.

## Implementation Notes
- Existing files to extend:
  - [`ios/AidaX/Shared/UI/AidaDocumentPicker.swift`](../../../ios/AidaX/Shared/UI/AidaDocumentPicker.swift)
  - [`ios/AidaX/Shared/UI/AidaViewModel.swift`](../../../ios/AidaX/Shared/UI/AidaViewModel.swift)
  - [`ios/AidaX/Shared/Audio/AidaStandaloneAudioManager.swift`](../../../ios/AidaX/Shared/Audio/AidaStandaloneAudioManager.swift)
- Depends on [`TICKET-039`](TICKET-039.md) and [`TICKET-040`](TICKET-040.md) (can run in parallel with [`TICKET-041`](TICKET-041.md) once the shell & view-model bindings are in place).
- Spec reference: [`PRD-TUNER.md`](../../../docs/prds/PRD-TUNER.md).
- Keep iOS Simulator verification explicitly flagged for macOS/Xcode (cannot be executed on the Linux devbox).

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
