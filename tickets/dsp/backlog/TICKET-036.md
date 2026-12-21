---
id: TICKET-036
status: backlog
assignee:
priority: medium
created: 2026-12-21
updated: 2026-12-21
---

# Dynamic DC blocker cutoff glide during `PARAM1`/`PARAM2` movement

## Description
Upstream `AidaDSP/AIDA-X` (`feature/aidax-v1.2.0`, commit `470cb05`) eliminates low-frequency thumps when moving conditioning knobs (`PARAM1` / `PARAM2`) on recurrent models. While either knob is moving, the DC blocker cutoff smoothly glides from 35 Hz up to 140 Hz and back down to 35 Hz once settled, hiding DC operating-point transients without ducking the signal level.

## Acceptance Criteria
- [ ] Detect `PARAM1` / `PARAM2` movement in `AidaEngine` (`crates/aidadx_core/src/pipeline/engine.rs`)
- [ ] Smoothly glide the DC blocker cutoff between 35 Hz (idle) and 140 Hz (moving) matching upstream `470cb05` timing and filter coefficient updates
- [ ] Respect the `dc_blocker` enable/bypass parameter and keep the audio path allocation-free
- [ ] Add unit tests verifying cutoff elevation during parameter sweeps, settling back to 35 Hz, and reduction of low-frequency DC step energy

## Implementation Notes
- Upstream reference commit on `AidaDSP/AIDA-X` `feature/aidax-v1.2.0`: `470cb05` (`src/aidadsp-plugin.cpp`).
- Check current DC blocker implementation in `crates/aidadx_core/src/pipeline/engine.rs` and `crates/aidadx_core/src/biquad/`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
