---
id: TICKET-035
status: review
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement Model Level Calibration (`input_level_dbu` & `output_level_dbu`)

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `7d86558`) dBu level calibration metadata support (`+12.0 dBu` nominal reference) to `aidadx_core::model` and `aidadx_cli`. See [`docs/prds/PRD-LEVEL-CALIBRATION.md`](../../../docs/prds/PRD-LEVEL-CALIBRATION.md).

## Acceptance Criteria
- [x] Parse optional `input_level_dbu` and `output_level_dbu` with upstream precedence (`metadata.*` first, top-level fallback).
- [x] Apply additive dB compensation (`input_gain_db += 12.0 - in_dbu`, `output_gain_db += out_dbu - 12.0`) alongside `in_gain`/`out_gain`.
- [x] Bit-identical gains for legacy models without dBu fields; safe handling of null/non-numeric/non-finite values.
- [x] Unit tests for calibration math, precedence, legacy parity, and `aidadx_cli` metadata display.

## Implementation Notes
- Full spec: [`docs/prds/PRD-LEVEL-CALIBRATION.md`](../../../docs/prds/PRD-LEVEL-CALIBRATION.md).
- Keep workspace MSRV `1.75.0`.
- Feature branch: `ticket/TICKET-035-level-calibration-dbu`.
- Verified: `cargo test -p aidadx_core model::` (15/15), `cargo test -p aidadx_cli` (6/6), `--no-default-features` PASS, `clippy -D warnings` 0 warnings.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
