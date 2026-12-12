---
id: TICKET-006
status: backlog
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-12
---

# Implement wgpu + egui rendering backend with boutique amp-head layout

## Description
Set up hardware-accelerated desktop rendering in `aidadx_ui` (`egui` + `wgpu`) implementing the **AIDA-X Amp-Head Design System** (`DESIGN.md` — *"The Acid-Lime Boutique Head"*). Replaces the legacy C++ violet-framed pedal card with a full-bleed physical guitar amp head (obsidian tolex shell, top telemetry meter rail, recessed diamond-mesh grille with acid-lime `AX` plate and dual OLED rig bays, brushed warm-bronze faceplate with immediate primary controls, and a collapsible Fine-Tune trim drawer).

## Acceptance Criteria
- [ ] `aidadx_ui` crate with `egui` + `wgpu` rendering (depends on `aidadx_core` only; zero `nih_plug` dependency)
- [ ] Full-bleed Amp-Head layout (`960x360` logical base, `920x340` min floor, expanding to `960x452` when `FINE-TUNE` drawer opens) with obsidian tolex shell (`#11100e`) and `#2e291e` piping — **no legacy purple outer window border**
- [ ] Zone 1 — Top Telemetry Rail (`36px`): `IN` & `OUT` meter slots on the left, `FINE-TUNE` drawer toggle (with modified-parameter dot indicator) and `"AIDA-X <format> v<version>"` label on the right
- [ ] Zone 2 — Recessed Head Grille Baffle (`124px`, `#13160f` mesh): anodized acid-lime brand plate (`#8bf700`..`#cdff05`, vector `ax.svg`, `"AIDA DSP · NEURAL HEAD"`, `"AI CRAFTED TONE"` in `#122607`) on the left (`4/12`), stacked `AMP` & `CAB` OLED rig bays (`#151c0e`) on the right (`8/12`)
- [ ] Zone 3 — Brushed Warm-Bronze Faceplate (`176px`, `#1c170c` -> `#2a220f` -> `#151412`): five signal-chain groups (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`) separated by `2px` `#3b3220` dividers
- [ ] Zone 4 — Collapsible `FINE-TUNE` Chassis Drawer (`92px`, `#181612`): smooth unfold exposing `EQBYPASS`, `DCBLOCKER`, `BASSFREQ`, `MIDFREQ`, `MIDQ`, `TREBLEFREQ`, and `ANTIALIASING`
- [ ] DPI-aware vector scaling (`egui::Context::pixels_per_point()`), industrial faceplate typography (`Barlow Condensed` + `JetBrains Mono` tabular readouts from `graphics/fonts/`), and responsive resize handling
- [ ] Shared `UiModel`/view-model reading `aidadx_core::pipeline::PARAMETERS` + `EngineOutputs` + `MeterBallistics`, covered by headless unit tests (no GPU required)

## Implementation Notes
- Normative visual tokens (colors, typography, radii, spacing, shadows, rules) live in root `DESIGN.md` and `.impeccable/design.json`; product scope lives in `PRODUCT.md`.
- Render chassis surfaces, mesh grille, anodized gradients, dividers, and vector SVG brand marks (`graphics/ax.svg`, `graphics/ax-amp.svg`, `graphics/ax-cab.svg`) procedurally via `egui::Painter` / tessellated paths rather than fixed-resolution PNG bitmaps (see `TICKET-014`).

## Audit 2026-11-07
Branch `ticket-006-wgpu-egui-backend` (commit b2c1a9c) changes the **C++/DPF** code (src/wgpu-egui/*.cpp + egui/wgpu-native submodules) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Update 2026-12-12 — Core state & impeccable Amp-Head Design (`DESIGN.md`)
- **Core contract (`TICKET-005` done):** Bind all labels, ranges, defaults, units, and enums to `aidadx_core::pipeline::PARAMETERS` (`params.rs`), values to `ParamSnapshot` / `AudioGraph`, 60 fps meters & `ModelInputSize` to `Arc<EngineOutputs>` (`outputs.rs`) + `MeterBallistics` (`meter.rs`), and file loading to `AudioGraph::load_model()` / `load_cabinet()` (`STATE_KEY_MODEL` = `json`, `STATE_KEY_CABINET` = `cabinet`).
- **Design contract (`DESIGN.md` committed):**
  - [x] Design system & tokens committed in `DESIGN.md`, `PRODUCT.md`, and `.impeccable/`
  - [x] Color, typography, elevation, and 4-zone Amp-Head layout (`960x360` / `960x452`) specified
  - [x] Vector-first asset decision recorded (procedural vector geometry + `graphics/*.svg`, replacing legacy PNG bitmaps — see `TICKET-014`)
- **Platform boundary:** Desktop uses `egui` + `wgpu` (`aidadx_ui`); iOS uses native `SwiftUI` (`TICKET-011`) sharing the exact `DESIGN.md` tokens and `aidadx_core::pipeline` semantics.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
