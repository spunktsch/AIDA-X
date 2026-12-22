---
id: TICKET-034
status: backlog
assignee: unassigned
priority: medium
created: 2026-12-22
updated: 2026-12-22
---

# Implement FastMathsProvider RNN Activations (`fast_tanh` / `fast_sigmoid`)

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `b5e2668`) order-7 odd-polynomial rational approximations for `tanh` and `sigmoid` (`> 55 dB SNR`, `1.4×–2.5×` speedup) into `aidadx_core::model`. See [`docs/prds/PRD-FAST-MATH.md`](../../../docs/prds/PRD-FAST-MATH.md).

## Acceptance Criteria
- [ ] Implement `fast_tanh` and `fast_sigmoid` with exact upstream polynomial coefficients and overflow/NaN guards for extreme inputs.
- [ ] Provide clean feature-flag/mode selection preserving existing exact-math golden parity tests.
- [ ] Verify `> 55 dB SNR` over `[-4.0, 4.0]` and end-to-end on bundled `tw40` model.
- [ ] Benchmark confirming `>= 1.4×` speedup on `LSTM-40` / `LSTM-80` / `GRU-40` inference.

## Implementation Notes
- Full spec: [`docs/prds/PRD-FAST-MATH.md`](../../../docs/prds/PRD-FAST-MATH.md).
- Keep workspace MSRV `1.75.0` and `--no-default-features` green.
- Feature branch: `ticket/TICKET-034-fast-math-rnn`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
