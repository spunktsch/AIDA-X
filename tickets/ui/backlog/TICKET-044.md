---
id: TICKET-044
status: backlog
assignee: unassigned
priority: low
created: 2026-12-30
updated: 2026-12-30
---

# Revisit Tone Stack PEAK/BP (MTYPE) Switch UX & Bandpass Behavior

## Description
The faceplate `PEAK / BP` (`ParameterIndex::MTYPE`, index `10`) switch was temporarily removed from the desktop (`aidadx_ui`) and iOS (`AidaTheme`, `AidaAmpHeadView`, `AidaEqStageView`) front panels to prevent accidental engagement of the 750 Hz single-bandpass mode, which bypasses Bass/Treble/Depth/Presence and causes a heavy muffled "blanket" level drop that makes toggling `EQBYPASS` feel like sudden harsh clipping.

The underlying DSP parameter `MTYPE` remains intact in `aidadx_core`, `aidadx_plugin`, and `aidadx_ios` for 100 % DPF / DAW preset / state ABI compatibility (defaulting to `0.0` = `PEAK`).

## Acceptance Criteria
- [ ] Decide whether `BP` (Bandpass) belongs in the `FINE-TUNE` drawer, as a dedicated filter/wah effect block, or remains hidden behind host automation only
- [ ] If re-exposed in UI: evaluate makeup gain / clear visual warning so switching between `PEAK` and `BP` does not cause an unexpected level jump when bypassing EQ
- [ ] Update desktop (`aidadx_ui`) and iOS SwiftUI (`AidaTheme`, `AidaAmpHeadView`, `AidaEqStageView`) consistently

## Implementation Notes
- Removed from `FACEPLATE_SWITCHES` in `crates/aidadx_ui/src/model.rs` (`PRE/POST` centered at `x_frac = 0.4600`)
- Removed from `AidaTheme.faceplateSwitches`, `AidaAmpHeadView`, and `AidaEqStageView` on iOS
- DSP routing lives in `AidaEngine::apply_tone_controls` (`crates/aidadx_core/src/pipeline/engine.rs`)

## Checklist
- [ ] UX decision finalized
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
