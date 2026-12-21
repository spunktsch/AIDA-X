---
id: TICKET-034
status: backlog
assignee:
priority: medium
created: 2026-12-21
updated: 2026-12-21
---

# Support `input_level_dbu` and `output_level_dbu` model calibration

## Description
Upstream `AidaDSP/AIDA-X` (`feature/aidax-v1.2.0`, commit `7d86558`) adds support for `input_level_dbu` and `output_level_dbu` calibration metadata when loading `.aidax`/`.json` models so models trained with standardized dBu capture references play back at calibrated gain levels.

## Acceptance Criteria
- [ ] Parse `input_level_dbu` and `output_level_dbu` fields (top-level and/or `metadata`, matching upstream `7d86558`) in `crates/aidadx_core/src/model/parser.rs`
- [ ] Apply the exact upstream gain calibration math and precedence with `in_gain` / `out_gain` in `DynamicModel` (`crates/aidadx_core/src/model/loader.rs`)
- [ ] Preserve identical behavior for legacy models that only specify `in_gain` / `out_gain` or omit calibration fields
- [ ] Add unit tests verifying calibration gain calculation, edge cases, and backward compatibility

## Implementation Notes
- Upstream reference commit on `AidaDSP/AIDA-X` `feature/aidax-v1.2.0`: `7d86558` (`src/aidadsp-plugin.cpp`).
- Inspect `git show 7d86558` for the exact dBu reference constant and fallback rules.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
