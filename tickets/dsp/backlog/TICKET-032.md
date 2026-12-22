---
id: TICKET-032
status: backlog
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement WaveNet Model Support (`A1`, `A2`, `A2Nano`) & Per-Model Warm-up

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commits `2988740`, `42b5f52`, `260e3f4`) WaveNet support and smart per-model warm-up sizing to `aidadx_core` and `aidadx_cli`. See [`docs/prds/PRD-WAVENET.md`](../../../docs/prds/PRD-WAVENET.md).

## Acceptance Criteria
- [ ] Parse and validate `architecture == "wavenet"` JSON/`.aidax` models for topologies `A1`, `A2`, and `A2Nano` across `input_size ∈ {1, 2, 3}` (reject unsupported topologies cleanly).
- [ ] Zero-allocation dilated causal 1D WaveNet inference (`DynamicModel::WaveNet`) with gated `tanh * sigmoid` (`A1`), `PReLU` (`A2`/`A2Nano`), and `input_skip`.
- [ ] Per-model warm-up: `receptive_field` silence samples for WaveNet, `0` samples for 1-input RNNs with stored initial state (`[h0, c0]`/`[h0]`), `2048` samples for legacy/conditioned RNNs.
- [ ] Differential parity tests vs upstream RTNeural (`max |err| < 1e-4`), zero-alloc RT test, and `aidadx_cli` validation passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-WAVENET.md`](../../../docs/prds/PRD-WAVENET.md).
- Keep workspace MSRV `1.75.0` and `cargo check -p aidadx_core --no-default-features` green.
- Feature branch: `ticket/TICKET-032-wavenet-models`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
