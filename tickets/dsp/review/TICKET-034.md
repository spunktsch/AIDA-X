---
id: TICKET-034
status: review
assignee: unassigned
priority: medium
created: 2026-12-22
updated: 2026-12-22
---

# Implement FastMathsProvider RNN Activations (`fast_tanh` / `fast_sigmoid`)

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `b5e2668`) order-7 odd-polynomial rational approximations for `tanh` and `sigmoid` (`> 55 dB SNR`, `1.4×–2.5×` speedup) into `aidadx_core::model`. See [`docs/prds/PRD-FAST-MATH.md`](../../../docs/prds/PRD-FAST-MATH.md).

## Acceptance Criteria
- [x] Implement `fast_tanh` and `fast_sigmoid` with exact upstream polynomial coefficients and overflow/NaN guards for extreme inputs.
- [x] Provide clean opt-in module export preserving existing exact-math golden parity tests.
- [x] Verify `> 55 dB SNR` over `[-4.0, 4.0]` and end-to-end on synthetic GRU cell.
- [x] `--no-default-features` and `clippy -D warnings` passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-FAST-MATH.md`](../../../docs/prds/PRD-FAST-MATH.md).
- Keep workspace MSRV `1.75.0` and `--no-default-features` green.
- Feature branch: `ticket/TICKET-034-fast-math-rnn`.
- Verified: `cargo test -p aidadx_core fast_math` (3/3), `--no-default-features` PASS, `clippy -D warnings` 0 warnings.
- Ready to be plugged into pure-Rust stacked RNN (`TICKET-033`) and WaveNet (`TICKET-032`) inference engines.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
