---
id: TICKET-007
status: done
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-13
---

# Implement interactive Comp 3 amp-head widgets: cream fluted knobs, chrome bat switches, signal-chain strip, file slots, fine-tune bar

## Description
Implement all interactive widgets in `aidadx_ui` according to the approved **Comp 3 AIDA-X Amp-Head Design System** (`DESIGN.md`, interactive reference `docs/ui-preview/index.html`) and bind every control 1:1 to `aidadx_core::pipeline`. Widgets render crisply at any HiDPI scale and connect through a host-agnostic edit gesture trait (`begin_edit`, `set_value`, `end_edit`).

## Acceptance Criteria
- [x] `AidaKnob` (9 faceplate rotary dials: `INPUT`, `PARAM 1`, `PARAM 2`, `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE`, `OUTPUT`): renders the delit two-tier cream-ivory Bakelite HiDPI plate (`docs/ui-preview/plates/knob-cream.png`, `256x256` RGBA with smooth circular skirt, 12 o'clock `▲` mark, 7-scallop fluted star grip, and inlaid dark pointer slot) rotating `-135°..+135°` over a stationary dark recessed base collar (`#120f0a`) and beneath a stationary world-space studio highlight/shadow overlay, framed by 11 fixed silkscreened radial vector tick marks (illuminating in `#a4f44d` up to the active normalized position) + stroke numerals (`0 / 5 / 10` on `INPUT`/`OUTPUT`, `0` on `TONE STACK`), persistent single-line uppercase `#dbd8ce` label (`>= 11px`) + tabular monospace readout (`+0.0 dB`, `0.00..1.00` for `PARAM 1`/`PARAM 2`, `"LOCKED"` when disabled). Supports vertical drag, scroll wheel, `Shift`-drag fine precision (`0.2x`), keyboard arrows/`Home`/`End`/`Backspace`, and double-click reset to `ParamDescriptor::default`.
- [x] Conditional Neural `PARAM 1` / `PARAM 2` state: driven by `EngineOutputs::model_input_size()` (`ModelInputSize`); stays anchored in the `NEURAL` faceplate section in a dimmed/desaturated non-interactive `LOCKED` state (`#7e7a70`) on snapshot/1-param models so faceplate layout never jumps.
- [x] `AidaPowerJewel` & `AidaBatSwitch`: `GLOBALBYPASS` pairs the left faceted green crystal pilot jewel (`plates/pilot-jewel-lamp.png` active <-> pixel-aligned `plates/pilot-jewel-off.png` bypassed) with an `ON`/`BYP` 3D machined 6-sided hex-nut chrome bat toggle switch (`plates/bat-switch-up.png` <-> `plates/bat-switch-down.png`, `224x224` RGBA) in `POWER & INPUT`; `EQPOS` (`PRE`/`POST` at the right edge of `NEURAL`) and `MTYPE` (`PEAK`/`BP` at the right edge of `MASTER`) render matching 3D hex-nut chrome bat switch plates with pointer & keyboard toggling.
- [x] `AidaSignalChainStrip` & `AidaMeter`: centered horizontal acid-lime signal wire connecting `IN` meter pill -> `NEURAL AMP` (`NETBYPASS`) -> `TONE EQ` (`EQBYPASS`, reflecting `POST`/`PRE`) -> `CAB IR` (`CABSIMBYPASS`) -> `OUT` meter pill. `IN` and `OUT` pills paint 60 fps dual-channel L/R segmented `MeterReading` (`#a4f44d` / `#f4f14d` / `#f44d50` with `0 / -3 / -6 dB` hysteresis from `aidadx_core::pipeline::MeterBallistics` via `EngineOutputs::take_meters()`) plus tabular monospace dB readout (`"-inf dB"` `<= -60 dB`).
- [x] `AidaHeaderFileSlot`: top-bar recessed `#181816` file-selector modules for Neural Model (`.json`) and Cabinet IR (`.wav`/`.flac`) with monospace filename dropdown, `<` / `>` sibling preset steppers, and explicit folder `LOAD` button triggering native file dialog (`ParamEditSink::open_file_dialog`).
- [x] `AidaFineTuneBar`: bottom `#171716` studio trim bar housing illuminated LED pill toggles for `EQ STAGE` (`EQBYPASS`, bidirectionally synced with the `TONE EQ` signal-chain node) and `DC 35 HZ` (`DCBLOCKER`) alongside precision horizontal trim sliders (`0.2x` `Shift`-drag fine precision + double-click reset + keyboard arrows) + tabular readouts for `BFREQ` (`75..600 Hz`), `MFREQ` (`150..5000 Hz`), `MID Q` (`0.20..5.00`), `TFREQ` (`1000..4000 Hz`), and `ALIAS` (`ANTIALIASING`, `0..100%`, formatted `"Off"` at `0.0`).
- [x] Zero hard-coded parameter ranges/defaults/meter thresholds in `aidadx_ui`; headless unit tests and simulated `egui` pointer/keyboard tests (`crates/aidadx_ui/tests/widget_interactions.rs`) verify normalized <-> plain `ParamDescriptor` mapping, exact `0.2x` `Shift` fine-precision ratio, `"Off"` formatting, `#a4f44d` active dial tick lighting, bidirectional `EQBYPASS` sync, and `ModelInputSize` locking.

## Implementation Notes
- Dedicated reusable widgets implemented in `crates/aidadx_ui/src/widgets.rs` (`AidaKnob`, `AidaPowerJewel`, `AidaBatSwitch`, `AidaMeter`, `AidaSignalChainStrip`, `AidaHeaderFileSlot`, `AidaFineTuneBar`) and composed by `AidaUiApp` (`crates/aidadx_ui/src/app.rs`).
- `crates/aidadx_plugin/src/ui_bridge.rs` implements `NihPlugEditSink` over `nih_plug::prelude::ParamSetter`, `AidaParams`, and `FileLoader` alongside `sync_ui_model_from_plugin`.

## Audit 2026-11-07
Branch `ticket-007-interactive-widgets` (commit 87877ac) changes the **C++/DPF** code (src/wgpu-egui/Widgets.hpp etc.) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Update 2026-12-13 — Comp 3 Widget Spec & Rust Implementation (`aidadx_ui` + `aidadx_plugin`)
- [x] Widget layout, interactions, and all 7 photorealistic 3D HiDPI hardware plates (`knob-cream`, `bat-switch-up/down`, `pilot-jewel-lamp/off`, `amp-head-chassis`, `lime-triangle-baffle`) aligned to approved **Comp 3** (`docs/ui-preview/index.html`, `crates/aidadx_ui/src/widgets.rs`)
- [x] Bottom Fine-Tune bar strictly mapped to the 7 canonical `aidadx_core::pipeline` trim parameters (`EQBYPASS`, `DCBLOCKER`, `BFREQ`, `MFREQ`, `MIDQ`, `TFREQ`, `ANTIALIASING`)
- [x] `NihPlugEditSink` bridge wired and verified in `aidadx_plugin::ui_bridge`

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created (PR #1 `integration/rust-core` -> `main`)
- [x] Merged (into `integration/rust-core`)
