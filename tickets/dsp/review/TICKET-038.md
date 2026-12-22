---
id: TICKET-038
status: review
assignee: unassigned
priority: medium
created: 2026-12-22
updated: 2026-12-22
---

# Implement Dynamic DC Blocker Cutoff Ramp during `PARAM1`/`PARAM2` Changes

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `470cb05`) dynamic DC blocker cutoff elevation (`35 Hz` → `140 Hz`, smoothed with `LinearValueSmoother`, `tau = 0.15 s`) while `PARAM1` or `PARAM2` are moving, plus `0.15 s` smoother time constant on `PARAM1`/`PARAM2`, suppressing low-frequency RNN fixed-point transients without ducking signal level. See [`docs/prds/PRD-DYNAMIC-DC-BLOCKER.md`](../../../docs/prds/PRD-DYNAMIC-DC-BLOCKER.md).

## Acceptance Criteria
- [x] Add `dc_blocker_fc_smoother` (`LinearValueSmoother`, `tau = 0.15 s`, `35 Hz` resting / `140 Hz` moving when `|cur - target| > 1e-4`) in `AidaEngine`.
- [x] Update `param1` / `param2` smoother time constant from `0.10 s` to `0.15 s` (verify/update any affected ramp-duration test).
- [x] Reset cutoff cleanly to `35.0 Hz` in `reset()` / `prepare()`, keep bit-exact steady-state parity, and respect `DCBLOCKER = false`.
- [x] Steady-state parity, sweep elevation, reset, and `--no-default-features` / clippy checks passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-DYNAMIC-DC-BLOCKER.md`](../../../docs/prds/PRD-DYNAMIC-DC-BLOCKER.md).
- Keep workspace MSRV `1.75.0`.
- Feature branch: `ticket/TICKET-038-dynamic-dc-blocker`.
- Verified: `cargo test -p aidadx_core pipeline::` (55/55), `--no-default-features` PASS, `clippy -D warnings` 0 warnings.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
