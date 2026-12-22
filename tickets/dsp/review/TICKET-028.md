---
id: TICKET-028
status: review
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-22
---

# Implement Chromatic Tuner (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Implement the low-latency (`< 20 ms`, `±0.5 cents`) Chromatic Tuner specified in [`docs/prds/PRD-TUNER.md`](../../../docs/prds/PRD-TUNER.md).
The RT audio thread only copies raw DI samples into a pre-allocated SPSC ring buffer (only when open) and applies a click-free mute ramp when `TUNER_MUTE` is enabled. Pitch detection runs off-RT using 4x decimation + McLeod Pitch Method (NSDF via `realfft` + parabolic interpolation) and publishes lock-free `AtomicTunerTelemetry` to the Comp 3 Needle/Strobe UI.

## Acceptance Criteria
- [x] Lock-free SPSC DI tap in `AidaEngine` (zero idle cost when closed, zero allocations when active) + `5 ms` click-free `TUNER_MUTE` ramp.
- [x] Off-RT MPM pitch detector (`aidadx_core::pipeline::tuner`) achieving `<= ±0.5 cents` accuracy from `E0 (20.6 Hz)` to `E6 (1318.5 Hz)` across `44.1 / 48 / 88.2 / 96 kHz` with 2nd-harmonic octave-error immunity.
- [x] Parameters `35..=39` (`TUNER_ACTIVE`, `TUNER_MUTE`, `TUNER_REF_A4`, `TUNER_DISPLAY`, `TUNER_ACCIDENTALS`) wired across plugin formats and standalone.
- [x] Comp 3 UI Tuner overlay with `NEEDLE` and `STROBE` modes, Acid-Lime in-tune lock indicator, `A4` calibration (`415–465 Hz`), and `MUTE / LIVE` toggle.
- [x] Synthetic multi-harmonic pitch accuracy, noise rejection, and zero-alloc RT tests passing.

## Implementation Notes
- Full technical specification, math, parameter table, and test plan: [`docs/prds/PRD-TUNER.md`](../../../docs/prds/PRD-TUNER.md).
- Reuse `realfft` already in `aidadx_core` for $O(N \log N)$ autocorrelation.
- Keep workspace MSRV `1.75.0`.
- Verified via independent Victory Audit (`331` workspace tests, `73/73` E2E tests in `tests/e2e_tuner_reverb/`, `0` clippy warnings, `max |err| = 0.1033 ct`).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
