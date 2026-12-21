---
id: TICKET-027
status: backlog
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-21
---

# Implement Key-Input Noise Gate (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Implement the guitar-first, zero-allocation Key-Input Noise Gate specified in [`docs/prds/PRD-GATE.md`](../../../docs/prds/PRD-GATE.md).
The gate taps the raw, uncompressed guitar DI as sidechain key input and supports `PRE`, `POST`, and `DUAL` VCA placement (before Stereo Delay/Reverb) with hysteresis, sidechain HPF, hold, adaptive release, optional lookahead, and lock-free gain-reduction telemetry.

## Acceptance Criteria
- [ ] Zero-allocation `NoiseGate` DSP module in `aidadx_core::pipeline::gate` with `PRE` / `POST` / `DUAL` placement and raw DI sidechain key detection.
- [ ] Parameters `24..=34` (`GATE_BYPASS` .. `GATE_LOOKAHEAD`) integrated across `aidadx_core`, `aidadx_plugin` (VST3, CLAP, AUv2, LV2, Standalone), with `GATE_BYPASS = true` default for legacy preset bit-exact parity.
- [ ] Sidechain HPF (`20–400 Hz`), hysteresis (`0–12 dB`), hold (`0–500 ms`), adaptive release mode, and click-free `5 ms` bypass crossfade.
- [ ] Lock-free GR meter (`gate_gain_reduction_db`) and state (`Closed` / `Hold` / `Open`) exposed to Comp 3 UI with `GATE` signal-chain pill & drawer.
- [ ] Unit, hysteresis, sidechain rejection, key-input isolation, and zero-alloc RT tests passing in `aidadx_core`.

## Implementation Notes
- Full technical specification, math, parameter table, and test plan: [`docs/prds/PRD-GATE.md`](../../../docs/prds/PRD-GATE.md).
- Preserve existing 24 DPF parameters (`0..=23`) and `dpf_state.rs` compatibility unchanged.
- Keep workspace MSRV `1.75.0`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
