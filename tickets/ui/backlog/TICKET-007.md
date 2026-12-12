---
id: TICKET-007
status: backlog
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-12
---

# Implement interactive amp-head widgets: fluted knobs, jewel/bat switches, meters, OLED rig bays

## Description
Implement all interactive widgets in `aidadx_ui` according to `DESIGN.md` (*"The Acid-Lime Boutique Head"*) and bind every control to `aidadx_core::pipeline`. Widgets render procedurally via vector geometry (`egui::Painter`) for crisp HiDPI scaling and connect through a host-agnostic edit gesture trait (`begin_edit`, `set_value`, `end_edit`).

## Acceptance Criteria
- [ ] `AidaKnob` (`62px` primary faceplate / `48px` Fine-Tune trim): vector 9-flute silhouette (`graphics/knob.svg` geometry, `#ecebe6` cap over `#181510` skirt collar), `-135°..+135°` pointer, 11 radial ticks illuminating in `#a4f44d`, persistent single-line uppercase `#f3efe4` label + tabular monospace readout (`0.00..1.00` canonical range for `PARAM 1`/`PARAM 2`; `Off` at `ANTIALIASING == 0.0`). Supports vertical drag, scroll wheel, `Shift`-drag fine precision (`0.2x`), and double-click reset to `ParamDescriptor::default`.
- [ ] Conditional Neural `PARAM 1` / `PARAM 2` state: driven by `EngineOutputs::model_input_size()` (`ModelInputSize`); stays anchored in the `NEURAL` section in a dimmed non-interactive `LOCKED` state (`#8f8d86`) when inactive so faceplate layout never jumps.
- [ ] `AidaPowerJewelSwitch` & `AidaPluginSwitch`: `GLOBALBYPASS` renders a `24px` octagonal-bezel faceted `#a4f44d` pilot jewel lamp above an `ON`/`BYP` hex-nut metallic bat-handle toggle; `EQPOS` (`PRE`/`POST`) and `MTYPE` (`BP`/`PEAK`) render two-pole hex-nut metallic bat-handle toggles (no flat web pill toggles on faceplate); Fine-Tune drawer provides illuminated pill toggles for `EQ SECTION` (`EQBYPASS`) and `DC BLOCKER (35 HZ)` (`DCBLOCKER`).
- [ ] `AidaMeter`: recessed `#181612` housing (`IN` / `OUT`) with `#0b0a08` track, `#a4f44d` / `#f4f14d` / `#f44d50` fill bar, and `58px` tabular monospace dB readout (`"-inf dB"` `<= -60 dB`), painting `MeterReading` from `aidadx_core::pipeline::MeterBallistics` (`EngineOutputs::take_meters()` at 60 fps).
- [ ] `AidaOledRigBay` (replaces legacy `AidaFilenameButton`): `44px` backlit `#151c0e` module with independent `#9ef902` `AMP`/`CAB` bypass pill (`ax-amp.svg` / `ax-cab.svg`), clickable monospace filename (dimmed + strikethrough when bypassed), live single-line `SNAPSHOT`/`1-PARAM`/`2-PARAM` or `2-STAGE IR` badge, explicit `LOAD` folder button, and `<` `>` sibling preset steppers.
- [ ] `AidaSectionGroup` & `2px` `#3b3220` machined dividers framing the 5 faceplate sections (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`) with `#b8ae96` silkscreen headers.
- [ ] Zero hard-coded parameter ranges/defaults/meter thresholds in `aidadx_ui`; headless unit tests verify normalized <-> plain `ParamDescriptor` mapping, `"Off"` formatting, and `ModelInputSize` locking.

## Implementation Notes
- Follow component tokens and rules in `DESIGN.md` (`The Tabular Telemetry Rule`, `The Single-Line Silkscreen Rule`, `The Jewel-Only Glow Rule`) and `.impeccable/design.json`.
- Expose a clean callback/trait interface (`ParamEditSink`) so `aidadx_plugin` can forward `begin_edit`/`set_parameter`/`end_edit` to `nih_plug` automation and standalone hosts can apply changes directly to `AudioGraph`.

## Audit 2026-11-07
Branch `ticket-007-interactive-widgets` (commit 87877ac) changes the **C++/DPF** code (src/wgpu-egui/Widgets.hpp etc.) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Update 2026-12-12 — Core state & impeccable Widget Spec (`DESIGN.md`)
- [x] Widget behavior bound 1:1 to `aidadx_core::pipeline` (`PARAMETERS`, `EngineOutputs`, `MeterBallistics`, `FileLoader`)
- [x] Widget visuals and states updated to `DESIGN.md` & `.impeccable/design.json` (shared token vocabulary with native SwiftUI views in `TICKET-011`)

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
