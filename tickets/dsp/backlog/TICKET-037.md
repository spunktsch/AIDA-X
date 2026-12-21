---
id: TICKET-037
status: backlog
assignee:
priority: medium
created: 2026-12-21
updated: 2026-12-21
---

# Port Spatial IR Grid (interpolated multi-position cabinet IRs)

## Description
Upstream `AidaDSP/AIDA-X` (`feature/aidax-v1.2.0`, commits `f6f852c` and `f4861d5`) introduces the **Spatial IR Grid**: when a loaded cabinet IR belongs to a pre-aligned capture grid named `<Cab>_<Mic>_<XX>_<ZZ>_<Angle>.wav`, AIDA-X automatically discovers sibling captures in the same folder, interpolates along distance, position, and angle, and blends a secondary microphone. Rebuilt IRs are computed on a background worker thread and swapped into the convolver with a 15 ms crossfade.

## Acceptance Criteria
- [ ] Implement `SpatialIRGrid` discovery, filename parsing (`<Cab>_<Mic>_<XX>_<ZZ>_<Angle>.wav`), trilinear/angular interpolation, and dual-mic blending in `crates/aidadx_core/src/ir/`
- [ ] Run grid IR synthesis on the background `FileLoader` worker thread and swap into `CabinetConvolver` with a 15 ms click-free crossfade without blocking the audio thread
- [ ] Append the new Spatial IR parameters after existing `ParameterIndex` entries so saved DAW presets and DPF state imports remain 100% backward compatible
- [ ] Expose Spatial IR Grid controls (distance, position, angle, mic blend) in `aidadx_ui`, `aidadx_plugin` (VST3/CLAP/AU/LV2/Standalone), and `aidadx_ios` when a grid IR is active
- [ ] Add unit and integration tests for grid parsing, interpolation accuracy, worker-thread rebuilds, and crossfade handoff

## Implementation Notes
- Upstream reference commits on `AidaDSP/AIDA-X` `feature/aidax-v1.2.0`: `f6f852c` (`src/SpatialIRGrid.hpp`, `src/DistrhoPluginCommon.hpp`, `src/aidadsp-plugin.cpp`) and `f4861d5` (`README.md`).
- Pay special attention to `ParameterIndex` count (`AtomicParamBridge` in `crates/aidadx_plugin/src/standalone/audio_io.rs` currently uses fixed `[AtomicU32; 21]` — update to `PARAMETERS.len()` or matching constant).

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
