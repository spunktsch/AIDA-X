---
id: TICKET-027
status: review
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-22
---

# Implement Key-Input Noise Gate (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Implement the guitar-first, zero-allocation Key-Input Noise Gate specified in [`docs/prds/PRD-GATE.md`](../../../docs/prds/PRD-GATE.md).
The gate taps the raw, uncompressed guitar DI as sidechain key input and supports `PRE`, `POST`, and `DUAL` VCA placement (before Stereo Delay/Reverb) with hysteresis, sidechain HPF, hold, adaptive release, optional lookahead, and lock-free gain-reduction telemetry.

## Acceptance Criteria
- [x] Zero-allocation `NoiseGate` DSP module in `aidadx_core::pipeline::gate` with `PRE` / `POST` / `DUAL` placement and raw DI sidechain key detection.
- [x] Parameters `24..=34` (`GATE_BYPASS` .. `GATE_LOOKAHEAD`) integrated across `aidadx_core`, `aidadx_plugin` (VST3, CLAP, AUv2, Standalone), with `GATE_BYPASS = true` default for legacy preset bit-exact parity. (LV2 extended ports intentionally deferred — see Implementation Notes.)
- [x] Sidechain HPF (`20–400 Hz`), hysteresis (`0–12 dB`), hold (`0–500 ms`), adaptive release mode, and click-free `5 ms` bypass crossfade.
- [x] Lock-free GR meter (`gate_gain_reduction_db`) and state (`Closed` / `Hold` / `Open`) exposed to Comp 3 UI with `GATE` signal-chain pill & drawer.
- [x] Unit, hysteresis, sidechain rejection, key-input isolation, and zero-alloc RT tests passing in `aidadx_core`.

## Implementation Notes
- Full technical specification, math, parameter table, and test plan: [`docs/prds/PRD-GATE.md`](../../../docs/prds/PRD-GATE.md).
- Preserve existing 24 DPF parameters (`0..=23`) and `dpf_state.rs` compatibility unchanged.
- Keep workspace MSRV `1.75.0`.
- **PDC Host Reporting**: `nih-plug` reports `engine.latency_samples()` via `context.set_latency_samples(...)` in `initialize()` and on changes in `process()`. AUv2 reports `engine.latency_samples() / out_sample_rate` for `kAudioUnitProperty_Latency` and notifies latency property listeners on changes.
- **LV2 Extended Ports Deferred**: `crates/aidadx_plugin/src/lv2.rs` intentionally remains legacy-only (28 fixed DPF ports, matching PR #16 `TICKET-028`/`TICKET-030`) to preserve existing host port numbering (`25..=27`). Adding LV2 extended ports (`24..=34`, `35..=39`, `56..=75`) and `lv2:latency` is recommended as a dedicated follow-up ticket.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
