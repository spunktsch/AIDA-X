---
id: TICKET-006
status: backlog
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-12
---

# Implement wgpu + egui rendering backend with pedalboard layout

## Description
Set up hardware-accelerated rendering. The desktop UI uses egui with wgpu backend. The pedalboard layout matches the current C++ design: dark metallic body with green accent gradient.

## Acceptance Criteria
- [ ] `aidadx_ui` crate with `egui` + `eframe` + `wgpu` dependencies
- [ ] Pedalboard background: gradient from `#1c170c` through `#2a220f` to `#131313`
- [ ] Green accent panel (current: `#8bf700` to `#cdff05` gradient)
- [ ] "AIDA" brand text and "AX" logo rendered via egui fonts/textures
- [ ] "AI CRAFTED TONE" subtitle
- [ ] Version label in top-right corner (format: "AIDA-X <format> v1.2.0")
- [ ] DPI-aware scaling (multiplier from egui context)
- [ ] Responsive resize handling

## Implementation Notes
- Current DPF UI uses NanoVG/OpenGL. Must replace with egui/wgpu.
- Pedalboard dimensions: 900x318 base, margins 20px left/right, 40px top, 20px bottom.
- Background texture from `graphics/png/background.png` -> load as egui texture.
- Knob/scale images from `graphics/png/knob.png`, `graphics/png/scale.png`.
- Logo images from `graphics/png/aida.png`, `graphics/png/ax.png`.

## Audit 2026-11-07
Branch `ticket-006-wgpu-egui-backend` (commit b2c1a9c) changes the **C++/DPF** code (src/wgpu-egui/*.cpp + egui/wgpu-native submodules) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Update 2026-12-12 — Core state after TICKET-005
TICKET-005 is done: `aidadx_core::pipeline` is now the format-agnostic engine API (no `nih_plug`). The UI must bind to it instead of re-implementing parameter/meter logic:
- Parameters: `PARAMETERS: [ParamDescriptor; 24]` (`crates/aidadx_core/src/pipeline/params.rs`) — names, ranges, defaults, units, enums (`EqPosition`, `MidType`, `ModelInputSize`). Build all labels/ranges from this table, never hard-code them.
- Values: `ParamSnapshot` / `AudioGraph::set_parameter()` / `AudioGraph::parameter()`.
- Outputs: `Arc<EngineOutputs>` from `AudioGraph::outputs()` (`outputs.rs`) — `take_meters()`, `model_input_size()`; lock-free, safe to poll from the UI thread at 60 fps.
- Meter display: `MeterBallistics` / `MeterReading` / `MeterColor` / `normalized_level()` (`meter.rs`) are a bit-exact port of `src/Widgets.hpp` — the UI only paints them.
- File loading: `AudioGraph::load_model()` / `load_cabinet()` with `FileSource` (`loader.rs`); state keys `STATE_KEY_MODEL` (`json`), `STATE_KEY_CABINET` (`cabinet`).

Additional acceptance criteria:
- [ ] `aidadx_ui` depends on `aidadx_core` only (no `nih_plug`); host integration (nih-plug editor, standalone window) lives in the frontend crates.
- [ ] A `UiModel`/view-model layer reads `PARAMETERS` + `EngineOutputs` and exposes them to widgets (shared with TICKET-007).
- [ ] Headless test: view-model reflects `ParamSnapshot` changes and meter updates without a GPU.

Scope note: this ticket is the **desktop** UI (egui + wgpu, embedded via nih-plug editor / standalone). iOS uses a native SwiftUI UI on top of the same core API (TICKET-011).

## Design Input (impeccable) — pending
A redesign proposal from impeccable is being prepared. Once available, store it as `docs/design/DESIGN.md` (+ screenshots/tokens) and update this ticket:
- [ ] Design document committed under `docs/design/`
- [ ] Color/typography/spacing tokens replace the legacy values above (gradients `#1c170c`…, accent `#8bf700`…) where the design differs
- [ ] Layout (900x318 pedalboard vs. new layout) confirmed or replaced
- [ ] Decision recorded whether legacy PNG assets (`graphics/png/*`) are still used (affects TICKET-014)

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
