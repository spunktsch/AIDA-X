---
id: TICKET-037
status: backlog
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement Spatial IR Grid (Trilinear Dual-Mic Cab IR + 15 ms Crossfade)

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commits `f6f852c`, `f4861d5`, `src/SpatialIRGrid.hpp`) Spatial IR Grid for multi-position, pre-aligned swept-sine cabinet IRs with automatic companion-mic discovery (`SM57`/`R121`/`AKG414`/`Other`), trilinear interpolation across `(Distance, Position, Angle)`, dual-mic blend, click-free `15 ms` convolver crossfades, and Comp 3 X/Z pad UI. See [`docs/prds/PRD-SPATIAL-IR-GRID.md`](../../../docs/prds/PRD-SPATIAL-IR-GRID.md).

## Acceptance Criteria
- [ ] Cross-platform `SpatialIrGrid` in `aidadx_core::ir::spatial` (`parse_filename`, `discover_mics`, `load_for_mic`, `interpolate`, dual-mic blend, transparent single-IR fallback).
- [ ] Background rendering with dirty-coalescing on `aidax-loader` thread + lock-free `15 ms` convolver crossfade in `AidaEngine` (zero RT allocs/frees).
- [ ] Parameters `IR1Dist`, `IR1Pos`, `IR1Angle`, `IR2Dist`, `IR2Pos`, `IR2Angle`, `IRBlend`, `IRMic1Type`, `IRMic2Type` wired without breaking legacy DPF IDs `0..=23` or existing FX IDs.
- [ ] Comp 3 interactive 2D speaker-cone X/Z pad + Angle + Mic Blend UI when spatial grid is active.
- [ ] Filename parsing, trilinear corner/midpoint/sparse-weight, blend, crossfade click-free, and zero-alloc RT tests passing.

## Implementation Notes
- Full spec: [`docs/prds/PRD-SPATIAL-IR-GRID.md`](../../../docs/prds/PRD-SPATIAL-IR-GRID.md).
- Keep workspace MSRV `1.75.0`.
- Feature branch: `ticket/TICKET-037-spatial-ir-grid`.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
