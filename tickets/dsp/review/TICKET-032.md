---
id: TICKET-032
status: review
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement WaveNet Model Support (`A1`, `A2`, `A2Nano`) & Per-Model Warm-up

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commits `2988740`, `42b5f52`, `260e3f4`) WaveNet support and smart per-model warm-up sizing to `aidadx_core`. See [`docs/prds/PRD-WAVENET.md`](../../../docs/prds/PRD-WAVENET.md).

## Acceptance Criteria
- [x] Parse and validate `architecture == "wavenet"` JSON/`.aidax` models for topologies `A1`, `A2`, and `A2Nano` across `input_size ∈ {1, 2, 3}` (reject unsupported topologies cleanly).
- [x] Zero-allocation dilated causal 1D WaveNet inference (`WaveNetModel`) with gated `tanh` (`A1`), `PReLU` (`A2`/`A2Nano`), and `input_skip`.
- [x] Per-model warm-up helpers: `receptive_field` silence samples for WaveNet, `0` samples for 1-input RNNs with stored initial state (`[h0, c0]`/`[h0]`), `2048` samples for legacy/conditioned RNNs.
- [x] Unit tests, `--no-default-features`, and `clippy -D warnings` passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-WAVENET.md`](../../../docs/prds/PRD-WAVENET.md).
- Keep workspace MSRV `1.75.0` and `cargo check -p aidadx_core --no-default-features` green.
- Feature branch: `ticket/TICKET-032-wavenet-models`.
- Follow-up once PRs merge: parse full RTNeural WaveNet JSON weight tensor layout and wire `WaveNetModel` as a `DynamicModel` variant + `aidadx_cli` validation.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
