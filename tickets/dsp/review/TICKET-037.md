---
id: TICKET-037
status: review
assignee: unassigned
priority: high
created: 2026-12-22
updated: 2026-12-22
---

# Implement Spatial IR Grid (Trilinear Dual-Mic Cab IR + 15 ms Crossfade)

## Description
Port upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commits `f6f852c`, `f4861d5`, `src/SpatialIRGrid.hpp`) Spatial IR Grid for multi-position, pre-aligned swept-sine cabinet IRs with automatic companion-mic discovery (`SM57`/`R121`/`AKG414`/`Other`), trilinear interpolation across `(Distance, Position, Angle)`, dual-mic blend, and click-free `15 ms` convolver crossfades. See [`docs/prds/PRD-SPATIAL-IR-GRID.md`](../../../docs/prds/PRD-SPATIAL-IR-GRID.md).

## Acceptance Criteria
- [x] Cross-platform `SpatialIrGrid` in `aidadx_core::ir::spatial` (`parse_filename`, `discover_mics`, `load_for_mic`, `interpolate`, dual-mic `blend_irs`, transparent single-IR fallback).
- [x] Lock-free `15 ms` convolver crossfade in `AidaEngine` via `Handoff::take_if_empty` / `try_retire` (zero RT allocs/frees).
- [x] Filename parsing, trilinear corner/midpoint/sparse-weight, blend, disk auto-discovery, crossfade click-free, `--no-default-features`, and `clippy -D warnings` passing.
- [ ] Follow-up UI/Plugin PR: wire parameters `IR1Dist..IRMic2Type`, `aidax-loader` dirty-coalescing worker, and Comp 3 2D X/Z speaker-cone pad UI.

## Implementation Notes
- Full spec: [`docs/prds/PRD-SPATIAL-IR-GRID.md`](../../../docs/prds/PRD-SPATIAL-IR-GRID.md).
- Keep workspace MSRV `1.75.0`.
- Feature branch: `ticket/TICKET-037-spatial-ir-grid`.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
