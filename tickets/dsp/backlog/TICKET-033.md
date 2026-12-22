---
id: TICKET-033
status: backlog
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement Stacked 2/3-Layer GRU & LSTM RNN Support

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `260e3f4`) stacked multi-layer RNN support (`{GRU, LSTM} × {8, 12, 16} × {2, 3 layers} × {1, 2, 3 inputs}` — 36 new model configs) to `aidadx_core` and `aidadx_cli`. See [`docs/prds/PRD-STACKED-RNN.md`](../../../docs/prds/PRD-STACKED-RNN.md).

## Acceptance Criteria
- [ ] Extend `model::{types,parser,loader,inference}` to support 2- and 3-layer homogeneous `GRU`/`LSTM` networks with `hidden_size ∈ {8, 12, 16}` and `input_size ∈ {1, 2, 3}`.
- [ ] Restore trailing initial states (`[h0]` / `[h0, c0]`) per layer on `reset()`.
- [ ] Pre-allocated intermediate scratch buffer for zero-alloc RT layer chaining.
- [ ] Full 36-config matrix load tests, differential accuracy test, malformed-input rejection, and zero-alloc RT audit passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-STACKED-RNN.md`](../../../docs/prds/PRD-STACKED-RNN.md).
- Coordinates with `TICKET-034` (Fast Math) and `TICKET-036` (Sample-Rate Correction per layer).
- Feature branch: `ticket/TICKET-033-stacked-rnn`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
