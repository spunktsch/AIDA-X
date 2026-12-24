---
id: TICKET-041
status: backlog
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
- [ ] **Enhanced Touch Rotary Knob (`AidaTouchWidgets.swift`)**:
  - Vertical drag with fine-adjust precision (slow drag or Shift/multi-touch option), double-tap reset to default, live value readout caption (`>= 11 pt`), and `>= 44x44 pt` hit box.
  - Supports locked/dimmed state (e.g. `PARAM1`/`PARAM2` based on `model_input_size`), `>100%` amber feedback warning arc (Delay), and Reduce Motion fallback.
  - VoiceOver accessibility (`accessibilityValue`, `accessibilityAdjustableAction`).
- [ ] **`AMP` Block Stage (`0..=20`)**:
  - Canonical Comp 3 acid-lime triangle-mosaic baffle with crisp `AX` monogram (derived from [`graphics/ax.svg`](../../../graphics/ax.svg)).
  - Bat-handle toggle / switch for `NETBYPASS` (`2`) and `DCBLOCKER` (`20`) access (or in I/O).
  - Core controls: `INPUT` (`INLEVEL` `1`), `PARAM 1` (`18`), `PARAM 2` (`19`), `MASTER` (`OUTLEVEL` `15`).
  - Dynamically locks/dims `PARAM 1` and `PARAM 2` strictly according to `model_input_size` (`1` = Snapshot both locked, `2` = 1-Param `PARAM 2` locked, `3` = 2-Param both active).
- [ ] **`EQ` Block Stage (`3..=14`)**:
  - Segmented toggles for `EQPOS` (`4`: `PRE`/`POST`) and `MTYPE` (`10`: `PEAK`/`BP`).
  - Primary rotary layout for `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE` plus accessible frequency/Q controls (`BASSFREQ`, `MIDFREQ`, `MIDQ`, `TREBLEFREQ`) via compact page/tab toggle so labels stay uncrowded on iPhone Portrait.
- [ ] **`GATE` Block Stage (`24..=34`)**:
  - Live key-level ring / meter and real-time Gain Reduction (GR) bar fed by `GateTelemetrySnapshot`.
  - Controls for `THRESH`, `HYST`, `ATTACK`, `HOLD`, `RELEASE`, `RANGE`, `SC HPF`, `POS`, `MODE`, `LOOKAHEAD`.
  - Explicit `LOOKAHEAD` badge showing `1.5 ms` latency hint when enabled (matching AUv3 PDC reporting).
- [ ] **`CAB` Block Stage (`16`)**:
  - Compact cabinet IR switcher displaying active `.wav`/`.flac` IR filename, `CABSIMBYPASS` (`16`) toggle, and quick button to import/pick a new IR via `AidaDocumentPicker`.
  - No Spatial IR Grid (`axis_mask` / 2-mic blend) in this v1 ticket.
- [ ] **`DELAY` Block Stage (`40..=55`)**:
  - 5-mode selector (`DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`).
  - `SYNC` toggle showing cyan `HOST` badge when synced to host transport / Tap Tempo, switching seamlessly between `TIME (ms)` and 18 musical subdivisions (`DELAY_SUBDIV_ID` `44`).
  - `FEEDBACK` (`46`) knob renders amber safety arc above `100%` (up to `110%` self-oscillation region).
  - Full control coverage (`RATIO`, `MIX`, `LOCUT`, `HICUT`, `MOD RATE`, `MOD DEPTH`, `DRIVE`, `DUCK`, `WIDTH`, `TRAILS`).
- [ ] **`REVERB` Block Stage (`56..=75`)**:
  - Era color selector (`1970s`, `1980s`, `NOW`) subtly tinting the Reverb faceplate accent/mood while preserving contrast.
  - 8-mode selector (`CONCERT HALL`, `BRIGHT HALL`, `PLATE`, `ROOM`, `CHAMBER`, `RANDOM SPACE`, `CHORUS SPACE`, `AMBIENCE`).
  - Latching `FREEZE` (`74`) button in icy-cyan active state and `TRAILS` (`75`) toggle.
  - Two-tier clean portrait layout covering primary knobs (`MIX`, `DECAY`, `PREDELAY`, `SIZE`, `ATTACK`, `DAMP HF/BF`) and secondary voicing (`DIFF EARLY/LATE`, `DAMP HS/BM`, `MOD RATE/DEPTH`, `LOCUT`, `HICUT`).

## Implementation Notes
- Existing files to extend / decompose:
  - [`ios/AidaX/Shared/UI/AidaTouchWidgets.swift`](../../../ios/AidaX/Shared/UI/AidaTouchWidgets.swift)
  - New focused SwiftUI stage views under `ios/AidaX/Shared/UI/` (e.g., `AidaAmpStageView.swift`, `AidaEqStageView.swift`, `AidaGateStageView.swift`, `AidaCabStageView.swift`, `AidaDelayStageView.swift`, `AidaReverbStageView.swift` — update `ios/AidaX/project.yml` if adding files).
- Depends on [`TICKET-039`](TICKET-039.md) and [`TICKET-040`](TICKET-040.md).
- Technical DSP & parameter specs:
  - [`PRD-GATE.md`](../../../docs/prds/PRD-GATE.md)
  - [`PRD-DELAY.md`](../../../docs/prds/PRD-DELAY.md)
  - [`PRD-REVERB.md`](../../../docs/prds/PRD-REVERB.md)
- Ensure `model_input_size == 0` (error / no model) surfaces a clear empty-state CTA to import a model instead of silently leaving controls dead.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
