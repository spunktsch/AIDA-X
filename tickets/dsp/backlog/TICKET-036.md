---
id: TICKET-036
status: backlog
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement Neural Model Sample-Rate Correction (`CubicInterp`)

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `ad90897`) `CubicInterp` sample-rate correction for recurrent models whenever `host_sr > model_sr` (`delay_samples = host_sr / model_sr`), ensuring accurate amp tone/sag at `88.2`, `96`, and `192 kHz`. See [`docs/prds/PRD-MODEL-SR-CORRECTION.md`](../../../docs/prds/PRD-MODEL-SR-CORRECTION.md).

## Acceptance Criteria
- [ ] Parse model sample rate (`samplerate` → `sample_rate` → `metadata.samplerate` → default `48000.0`).
- [ ] Pre-allocated circular hidden/cell state history + 4-point cubic Lagrange interpolation when `host_sr > model_sr`, with fast-path bit-exact parity at `delay_samples == 1.0`.
- [ ] Reconfigure `delay_samples` on `AidaEngine::prepare()` sample-rate changes and on model swaps (WaveNet excluded, stacked RNNs supported per layer).
- [ ] Metadata precedence, `48 kHz` parity, `48 vs 88.2/96 kHz` spectral consistency, and zero-alloc RT tests passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-MODEL-SR-CORRECTION.md`](../../../docs/prds/PRD-MODEL-SR-CORRECTION.md).
- Keep workspace MSRV `1.75.0` and `--no-default-features` green.
- Feature branch: `ticket/TICKET-036-model-sr-correction`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
