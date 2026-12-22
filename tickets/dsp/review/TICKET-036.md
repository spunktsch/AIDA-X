---
id: TICKET-036
status: review
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement Neural Model Sample-Rate Correction (`CubicInterp`)

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `ad90897`) `CubicInterp` sample-rate correction for recurrent models whenever `host_sr > model_sr` (`delay_samples = host_sr / model_sr`), ensuring accurate amp tone/sag at `88.2`, `96`, and `192 kHz`. See [`docs/prds/PRD-MODEL-SR-CORRECTION.md`](../../../docs/prds/PRD-MODEL-SR-CORRECTION.md).

## Acceptance Criteria
- [x] Parse model sample rate (`samplerate` → `sample_rate` → `metadata.samplerate` → default `48000.0`).
- [x] Pre-allocated circular hidden/cell state history (`CubicStateDelay`) + 4-point cubic Lagrange interpolation for `host_sr > model_sr`, with fast-path bit-exact parity at `delay_samples == 1.0`.
- [x] Reconfigure `delay_samples` on `AidaEngine::prepare()` sample-rate changes and on model swaps.
- [x] Metadata precedence, `48 kHz` parity, polynomial exactness, `--no-default-features`, and `clippy -D warnings` passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-MODEL-SR-CORRECTION.md`](../../../docs/prds/PRD-MODEL-SR-CORRECTION.md).
- Keep workspace MSRV `1.75.0` and `--no-default-features` green.
- Feature branch: `ticket/TICKET-036-model-sr-correction`.
- Note: Pure-Rust `CubicStateDelay` + `DynamicModel::prepare_sample_rate()` + engine lifecycle hooks are ready. Applying the delay line inside live C++ `aidadx_rtneural` recurrence follows either upgrading `aidadx_rtneural` to the MaxPayne86 fork or switching recurrent inference to the pure-Rust engine (`TICKET-033`).
- Verified: `cargo test -p aidadx_core sr_correction` (2/2), `model_sample_rate` (1/1), `--no-default-features` PASS, `clippy -D warnings` 0 warnings.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
