---
id: TICKET-007
status: backlog
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-12
---

# Implement interactive widgets: knobs, switches, meters, file buttons

## Description
Port all UI widgets from `src/Widgets.hpp` to egui. Each widget must support mouse interaction (drag, click, double-click) and render at the correct position on the pedalboard.

## Acceptance Criteria
- [ ] `AidaKnob`: rotary knob with tick markers, rotating image, value display on drag. Supports drag, scroll, double-click reset.
- [ ] `AidaPluginSwitch`: vertical toggle with labeled ON/OFF states. Smooth animation on toggle.
- [ ] `AidaMeter`: peak meter with color-coded fill (green #a4f44d, yellow #f4f14d, red #f44d50). Shows "INPUT"/"OUTPUT" label and dB value.
- [ ] `AidaFilenameButton`: file loader with toggle icon (amp/cab) and filename text. Shows hint text on hover.
- [ ] `AidaSplitter`: thin vertical decorative line (4px wide, gray, 48% opacity).
- [ ] All widgets DPI-scaled and positionable via `egui::Ui` nesting.
- [ ] Widget callback system connects to parameter change events.

## Implementation Notes
- Knob rendering: current C++ draws knob image rotated based on normalized value. egui approach: use `egui::Response::hovered` + `emath::Rot64` for rotation.
- Switch rendering: rounded rect with animated circle position. Can use egui's built-in `toggle_value` with custom style.
- Meter: custom paint callback with gradient fill and color transitions.
- File buttons: composite widget (switch + text button).

## Audit 2026-11-07
Branch `ticket-007-interactive-widgets` (commit 87877ac) changes the **C++/DPF** code (src/wgpu-egui/Widgets.hpp etc.) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Update 2026-12-12 — Core state after TICKET-005
Widget logic that used to live in `src/Widgets.hpp` is now available in `aidadx_core::pipeline`; widgets must use it instead of duplicating it:
- `AidaMeter` → paint `MeterReading` from `MeterBallistics::update()` (`meter.rs`): `normalized`, `filtered_db`, `is_silent` ("-inf dB"), `MeterColor` with the 0/-3/-6 dB hysteresis already applied (`MeterColor::rgb()`/`hex()` = `#A4F44D`/`#F4F14D`/`#F44D50`). Feed it from `EngineOutputs::take_meters()`.
- `AidaKnob` / `AidaPluginSwitch` → range, default (double-click reset), unit, step (`integer`/`is_discrete()`), and enum labels come from `PARAMETERS[i]` (`ParamDescriptor`, `params.rs`). `INLPF` shows "Off" at 0.0; `GLOBALBYPASS` labels are `PROCESSING`/`BYPASSED`.
- `PARAM1`/`PARAM2` visibility follows `EngineOutputs::model_input_size()` (`ModelInputSize`).
- `AidaFilenameButton` → `AudioGraph::load_model()` / `load_cabinet()` with `FileSource`; persisted under `STATE_KEY_MODEL` / `STATE_KEY_CABINET`.

Additional acceptance criteria:
- [ ] No hard-coded parameter ranges/labels/meter thresholds in `aidadx_ui`; all read from `aidadx_core::pipeline`.
- [ ] Widget → parameter changes go through one callback/edit API (begin/set/end gesture) so nih-plug host automation works.
- [ ] Unit tests for widget value mapping (normalized ↔ plain via `ParamDescriptor`) run headless.

## Design Input (impeccable) — pending
Widget look (knob style, switch style, meter style, typography, touch targets) will follow the impeccable redesign once it is committed under `docs/design/` (see TICKET-006). The legacy visual specs above remain the fallback until then.
- [ ] Widget visuals updated to the committed design
- [ ] Shared design tokens used by both egui widgets (desktop) and SwiftUI views (iOS, TICKET-011)

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
