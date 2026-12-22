---
id: TICKET-033
status: review
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement Stacked 2/3-Layer GRU & LSTM RNN Support

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `260e3f4`) stacked multi-layer RNN support (`{GRU, LSTM} × {8, 12, 16} × {2, 3 layers} × {1, 2, 3 inputs}` — 36 new model configs) to `aidadx_core` and `aidadx_cli`. See [`docs/prds/PRD-STACKED-RNN.md`](../../../docs/prds/PRD-STACKED-RNN.md).

## Acceptance Criteria
- [x] Support 2- and 3-layer homogeneous `GRU`/`LSTM` networks with `hidden_size ∈ {8, 12, 16}` and `input_size ∈ {1, 2, 3}` in `aidadx_core::model::stacked_rnn`.
- [x] Restore trailing initial states (`[h0]` / `[h0, c0]`) per layer on `reset()`.
- [x] Pre-allocated intermediate scratch buffers for zero-alloc RT layer chaining.
- [x] Full 36-config matrix load/run tests, initial-state restore test, malformed-input rejection, `--no-default-features`, and `clippy -D warnings` passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-STACKED-RNN.md`](../../../docs/prds/PRD-STACKED-RNN.md).
- Coordinates with `TICKET-034` (Fast Math) and `TICKET-036` (Sample-Rate Correction per layer).
- Feature branch: `ticket/TICKET-033-stacked-rnn`.
- Pure-Rust `StackedRnnModel` leaves existing single-layer `aidadx_rtneural` path bit-identical; wiring it as a `DynamicModel` variant can follow once PR #19/#20 land.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
