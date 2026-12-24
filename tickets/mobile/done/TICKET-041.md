---
id: TICKET-041
status: done
assignee: unassigned
priority: high
created: 2026-12-24
updated: 2026-12-24
---

# Compact iOS Focused Block Stages & Touch Widgets (`GATE`, `AMP`, `EQ`, `CAB`, `DELAY`, `REVERB`)

## Description
Implement the 6 focused DSP block stages and enhanced tactile SwiftUI widgets in [`ios/AidaX/Shared/UI/AidaTouchWidgets.swift`](../../../ios/AidaX/Shared/UI/AidaTouchWidgets.swift) (plus focused subviews) so every block in the compact iOS signal chain delivers boutique Comp 3 visual craft, responsive one-thumb drag control, and full parity with the Rust `aidadx_core` DSP engine (`0..=75`).

Interactive mockup reference: [`docs/mockups/aidax_ios_compact_mockup.html`](../../../docs/mockups/aidax_ios_compact_mockup.html) (reusing standalone `knob-cream`, `bat-switch-up/down`, and `pilot-jewel-lamp/off` plates from `docs/ui-preview/plates/`).

## Acceptance Criteria
- [x] **Enhanced Touch Rotary Knob (`AidaTouchWidgets.swift`)**:
  - Vertical drag with fine-adjust precision (`0.3x` when dragging sideways `> 40 pt`), double-tap reset to default, live value readout caption (`>= 11 pt`), and `>= 44x44 pt` hit box (`minWidth: 64, minHeight: 92`).
  - Supports locked/dimmed state (e.g. `PARAM1`/`PARAM2` based on `model_input_size`), `>100%` amber feedback warning arc (Delay), optional Gate sidechain key ring, and Reduce Motion fallback.
  - VoiceOver accessibility (`accessibilityValue`, `accessibilityHint`, `accessibilityAdjustableAction`).
- [x] **`AMP` Block Stage (`0..=20`)**:
  - Canonical Comp 3 acid-lime triangle-mosaic baffle with crisp `AX` monogram (derived from [`graphics/ax.svg`](../../../graphics/ax.svg)).
  - Bat-handle toggle / switch for `NETBYPASS` (`2`) and `DCBLOCKER` (`20`) access in I/O.
  - Core controls: `INPUT` (`INLEVEL` `1`), `PARAM 1` (`18`), `PARAM 2` (`19`), `MASTER` (`OUTLEVEL` `15`).
  - Dynamically locks/dims `PARAM 1` and `PARAM 2` strictly according to `model_input_size` (`1` = Snapshot both locked, `2` = 1-Param `PARAM 2` locked, `3` = 2-Param both active), plus explicit Import CTA when `model_input_size == 0`.
- [x] **`EQ` Block Stage (`3..=14`)**:
  - Chrome bat switches for `EQPOS` (`4`: `PRE`/`POST`) and `MTYPE` (`10`: `PEAK`/`BP`).
  - Primary rotary layout for `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE` plus accessible frequency/Q controls (`BASSFREQ`, `MIDFREQ`, `MIDQ`, `TREBLEFREQ`) via compact `TONE` / `FREQ / Q` page toggle.
- [x] **`GATE` Block Stage (`24..=34`)**:
  - Live key-level ring and real-time Gain Reduction (GR) bar + 3-state LED fed by `GateTelemetrySnapshot`.
  - Controls for `THRESH`, `HYST`, `ATTACK`, `HOLD`, `RELEASE`, `RANGE`, `SC HPF`, `POS`, `MODE`, `LOOKAHEAD`.
  - Explicit `LOOKAHEAD` badge showing `1.5 ms PDC` hint when enabled.
- [x] **`CAB` Block Stage (`16`)**:
  - Compact cabinet IR switcher displaying active `.wav`/`.flac` IR filename, stylized IR trace, `CABSIMBYPASS` (`16`) toggle, and quick button to import/pick a new IR via `AidaDocumentPicker`.
  - No Spatial IR Grid (`axis_mask` / 2-mic blend) in this v1 ticket.
- [x] **`DELAY` Block Stage (`40..=55`)**:
  - 5-mode selector (`DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`).
  - `SYNC` toggle showing cyan `HOST` badge when synced to host transport, switching seamlessly between `TIME (ms)` and 18 musical subdivisions (`DELAY_SUBDIV_ID` `44`).
  - `FEEDBACK` (`46`) knob renders amber safety arc above `100%` (up to `110%`).
  - Full control coverage (`RATIO`, `MIX`, `LOCUT`, `HICUT`, `MOD RATE`, `MOD DEPTH`, `DRIVE`, `DUCK`, `WIDTH`, `TRAILS`).
- [x] **`REVERB` Block Stage (`56..=75`)**:
  - Era color selector (`1970s`, `1980s`, `NOW`) subtly tinting the Reverb faceplate accent/mood while preserving contrast.
  - 8-mode selector menu read dynamically from Rust descriptors.
  - Latching `FREEZE` (`74`) button in icy-cyan active state and `TRAILS` (`75`) toggle.
  - Two-tier clean portrait layout covering primary knobs (`MIX`, `DECAY`, `PRE-DELAY`, `SIZE`, `ATTACK`, `DAMP HF/BF`) and secondary voicing (`DIFF EARLY/LATE`, `DAMP HS/BM`, `MOD RATE/DEPTH`, `LO CUT`, `HI CUT`).

## Implementation Notes
- Updated / created files:
  - [`ios/AidaX/Shared/UI/AidaTouchWidgets.swift`](../../../ios/AidaX/Shared/UI/AidaTouchWidgets.swift)
  - [`ios/AidaX/Shared/UI/AidaGateStageView.swift`](../../../ios/AidaX/Shared/UI/AidaGateStageView.swift)
  - [`ios/AidaX/Shared/UI/AidaEqStageView.swift`](../../../ios/AidaX/Shared/UI/AidaEqStageView.swift)
  - [`ios/AidaX/Shared/UI/AidaCabStageView.swift`](../../../ios/AidaX/Shared/UI/AidaCabStageView.swift)
  - [`ios/AidaX/Shared/UI/AidaDelayStageView.swift`](../../../ios/AidaX/Shared/UI/AidaDelayStageView.swift)
  - [`ios/AidaX/Shared/UI/AidaReverbStageView.swift`](../../../ios/AidaX/Shared/UI/AidaReverbStageView.swift)
  - [`ios/AidaX/Shared/UI/AidaAmpHeadView.swift`](../../../ios/AidaX/Shared/UI/AidaAmpHeadView.swift)
  - [`crates/aidadx_ios/tests/ios_project_integrity.rs`](../../../crates/aidadx_ios/tests/ios_project_integrity.rs)
- Stacked on [`TICKET-040`](TICKET-040.md) (`ticket/TICKET-040-ios-compact-shell`, PR #29).
- Note: `ios/AidaX/project.yml` already includes `path: Shared/UI` recursively so new stage files are picked up automatically by XcodeGen.
- Note: Xcode compilation & Simulator screenshot verification must be run on macOS / Xcode CI.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [x] Merged (PR #30, `66540fb`)
