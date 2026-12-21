---
id: TICKET-029
status: backlog
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-21
---

# Implement Stereo Delay & Mono-to-Stereo FX Loop (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Upgrade `AidaEngine::process_stereo` to a true Mono-to-Stereo post-cab FX loop and implement the 5-mode Stereo Delay specified in [`docs/prds/PRD-DELAY.md`](../../../docs/prds/PRD-DELAY.md) (`DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`), complete with host BPM tempo sync, tap tempo, sidechain ducking, feedback loop EQ/saturation, and trails on bypass.

## Acceptance Criteria
- [ ] `AidaEngine::process_stereo` upgraded to true stereo after Master (with mono `1->1` sum fallback in `process()` and bit-exact bypass parity for legacy presets).
- [ ] `TransportContext` (`tempo_bpm`, `is_playing`) wired from `nih-plug` (VST3/CLAP), AUv2, LV2, and Standalone Tap-Tempo.
- [ ] Zero-allocation `StereoDelay` DSP module (`1–2500 ms`, Hermite cubic interpolation, 5 modes, wow/flutter, `tanh` safety limiter up to `110%` feedback, sidechain ducking, trails).
- [ ] Parameters `40..=55` (`DELAY_BYPASS` .. `DELAY_TRAILS`) integrated with Comp 3 `DELAY` signal-chain pill & FX bay.
- [ ] Impulse timing, tempo-sync math, Ping-Pong L/R separation, self-oscillation stability, trails, and zero-alloc RT tests passing.

## Implementation Notes
- Full technical specification, math, parameter table, and test plan: [`docs/prds/PRD-DELAY.md`](../../../docs/prds/PRD-DELAY.md).
- Coordinates directly with `TICKET-030` (Stereo Reverb) on the shared post-cab stereo split.
- Keep workspace MSRV `1.75.0`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
