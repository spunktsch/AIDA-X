---
id: TICKET-030
status: review
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-22
---

# Implement Algorithmic Stereo Reverb — Valhalla VintageVerb-Inspired (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Implement the Valhalla VintageVerb-inspired Algorithmic Stereo Reverb specified in [`docs/prds/PRD-REVERB.md`](../../../docs/prds/PRD-REVERB.md) at the end of AIDA-X's post-cab stereo chain (`... -> Stereo Delay -> Stereo Reverb -> Global Bypass`).
Features an 8-channel unitary Fast Walsh-Hadamard FDN + 4-stage modulated all-pass diffuser, 3 authentic Color Eras (`1970s`, `1980s`, `NOW`), 8 curated modes (`Concert Hall`, `Plate`, `Room`, `Chamber`, `Ambience`, `Dirty Hall`, `Nonlin`, `Cathedral`), full Damping/Shape/Diffusion/Mod/EQ controls, `FREEZE`, and `TRAILS`.

## Acceptance Criteria
- [x] Zero-allocation `VintageReverb` DSP module in `aidadx_core::pipeline::reverb` (Pre-Delay `0–500 ms`, 4-stage all-pass diffuser, 8-channel FWHT FDN with mutually prime delays, per-line 2-band damping, era-colored modulation).
- [x] 3 Color Eras (`1970s`, `1980s`, `NOW`) and 8 curated modes (`Concert Hall`, `Plate`, `Room`, `Chamber`, `Ambience`, `Dirty Hall`, `Nonlin`, `Cathedral`) + `FREEZE` + `TRAILS`.
- [x] Parameters `56..=75` (`REVERB_BYPASS` .. `REVERB_TRAILS`) integrated with Comp 3 `REVERB` signal-chain pill & Valhalla-style 3-zone FX bay.
- [x] `RT60` accuracy (`±10%` via Schroeder integration), Color Era spectral roll-off, stereo decorrelation (`|r_LR| < 0.25`), 60 s stability/denormal, trails, and zero-alloc RT tests passing.

## Implementation Notes
- Full technical specification, math, parameter table, and test plan: [`docs/prds/PRD-REVERB.md`](../../../docs/prds/PRD-REVERB.md).
- Upgraded `AidaEngine::process_stereo` / `process_channels` to true post-cab stereo (with mono downmix in `process()` and bit-exact bypass parity for legacy presets).
- Keep workspace MSRV `1.75.0`.
- Verified via independent Victory Audit (`331` workspace tests, `73/73` E2E tests in `tests/e2e_tuner_reverb/`, `0` clippy warnings, `CountingAllocator (0, 0)`).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
