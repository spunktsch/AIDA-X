---
id: TICKET-006
status: backlog
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-13
---

# Implement wgpu + egui rendering backend with Comp 3 Neural-DSP amp-head layout

## Description
Set up hardware-accelerated desktop rendering in `aidadx_ui` (`egui` + `wgpu`) implementing the approved **Comp 3 AIDA-X Amp-Head Design System** (`DESIGN.md` — *"The Acid-Lime Boutique Head"*, visual reference `docs/ui-preview/index.html` & `.impeccable/mocks/comp-3.png`). Replaces the legacy C++ violet-framed pedal card with a Neural-DSP-inspired studio guitar amp-head stage: slim top file-loader header, centered interactive signal-chain node strip, physical black-tolex amp-head cabinet featuring AIDA-X's original vivid acid-lime low-poly geometric triangle mosaic (`graphics/background.svg`) on the upper baffle above a 5-section brushed warm-bronze control faceplate, and a slim bottom `FINE-TUNE` studio trim bar.

## Acceptance Criteria
- [ ] `aidadx_ui` crate with `egui` + `wgpu` rendering (depends on `aidadx_core` only; zero `nih_plug` dependency)
- [ ] `16:9` Studio Amp-Head stage (`1120x630` / `1280x720` logical default, `960x540` min resizable floor, proportional DPI-aware scaling via `egui::Context::pixels_per_point()`) on dark studio charcoal ground (`#121210`) — **no legacy purple outer window border**
- [ ] **Zone 1 — Top Studio Utility Header:** `AIDA-X · NEURAL GUITAR AMP` brand lockup on the left, recessed `.json` Neural Model selector slot (dropdown + `>` stepper + explicit folder `LOAD` button), recessed `.wav`/`.flac` Cabinet IR selector slot (dropdown + `<` `>` steppers + folder `LOAD`), and host sample-rate / format utility readout on the right
- [ ] **Zone 2 — Centered Interactive Signal-Chain Strip:** Horizontal acid-lime signal connector wire linking 5 hardware pills: `IN` live tri-color peak meter (`dB` + bar) -> `NEURAL AMP` (`NETBYPASS` toggle pill) -> `TONE EQ` (`EQBYPASS` toggle pill indicating `POST`/`PRE`) -> `CAB IR` (`CABSIMBYPASS` toggle pill) -> `OUT` live tri-color peak meter (`dB` + bar)
- [ ] **Zone 3 — Physical Black-Tolex Amp-Head Cabinet:** Sculpted black textured tolex enclosure (`#141311`) with top leather carry handle, matte corner protectors, and lower-right riveted gunmetal `AIDA-X` nameplate:
  - **Upper Recessed Baffle:** Full-width original AIDA-X vivid acid-lime low-poly geometric triangle mosaic (`graphics/background.svg`, `#8bf700`..`#cdff05`, *no* hex/diamond mesh grille) with dark inner bevel/vignette and centered dark forest-black (`#162406`) `AX` (`graphics/ax.svg`) + `AIDA DSP` + `AI CRAFTED TONE`
  - **Lower 5-Section Brushed Warm-Bronze Faceplate (`#1c170c` -> `#2a220f`):** `POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, and `MASTER` framed by thin brass vertical dividers and horizontal header rules
- [ ] **Zone 4 — Bottom `FINE-TUNE` Studio Trim Bar (`#171716`):** Rule-framed centered `FINE-TUNE` title above AIDA-X's **7 real `aidadx_core::pipeline` trim parameters** (`EQ STAGE` = `EQBYPASS`, `DC 35 HZ` = `DCBLOCKER`, `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ALIAS` = `ANTIALIASING` displaying `"Off"` at `0.0%`) plus bottom-right `v<Version>` stamp (do **not** expose non-existent `NOISE GATE / OVERDRIVE / REVERB` placeholders from the raw AI comp)
- [ ] Self-hosted typography (`Lexend`, `Public Sans`, `Barlow Condensed`, and `JetBrains Mono` tabular numerals from `graphics/fonts/`) with `>= 11px` functional UI text floor
- [ ] Shared `UiModel`/view-model reading `aidadx_core::pipeline::PARAMETERS` + `EngineOutputs` + `MeterBallistics`, covered by headless unit tests (no GPU required)

## Implementation Notes
- Normative visual tokens live in root `DESIGN.md` and `.impeccable/design.json`; interactive reference implementation lives in `docs/ui-preview/index.html` (`styles.css`, `app.js`, and 7 provenance-embedded HiDPI 3D hardware plates in `docs/ui-preview/plates/`).
- Use the Neural-DSP-grade hybrid rendering model established in `docs/ui-preview/`: composite the 7 pre-rendered HiDPI hardware plates (`amp-head-chassis.png`, `lime-triangle-baffle.png`, `pilot-jewel-lamp.png`, `pilot-jewel-off.png`, `knob-cream.png`, `bat-switch-up.png`, `bat-switch-down.png`, `TICKET-014`) as mipmapped GPU textures while drawing silkscreened radial scales, typography, signal-chain pills, and 60 fps segmented stereo meters directly on the GPU (`egui`/`wgpu`). Keep stationary world-space top-left highlight / bottom-right drop shadow separated from the rotating `knob-cream.png` sprite.

## Audit 2026-11-07
Branch `ticket-006-wgpu-egui-backend` (commit b2c1a9c) changes the **C++/DPF** code (src/wgpu-egui/*.cpp + egui/wgpu-native submodules) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Update 2026-12-13 — Approved Comp 3 Redesign (`DESIGN.md` & `docs/ui-preview/`)
- **Core contract (`TICKET-005` done):** Bind all labels, ranges, defaults, units, and enums to `aidadx_core::pipeline::PARAMETERS` (`params.rs`), values to `ParamSnapshot` / `AudioGraph`, 60 fps meters & `ModelInputSize` to `Arc<EngineOutputs>` (`outputs.rs`) + `MeterBallistics` (`meter.rs`), and file loading to `AudioGraph::load_model()` / `load_cabinet()` (`STATE_KEY_MODEL` = `json`, `STATE_KEY_CABINET` = `cabinet`).
- **Comp 3 visual contract approved:**
  - [x] Neural-DSP-style black-tolex amp head with top leather handle + original AIDA-X acid-lime triangle-mosaic upper baffle (`graphics/background.svg` / `plates/lime-triangle-baffle.png`) approved by user (`Comp 3`)
  - [x] All 7 photorealistic HiDPI hardware plates (`amp-head-chassis`, `lime-triangle-baffle`, `pilot-jewel-lamp`, `pilot-jewel-off`, `knob-cream`, `bat-switch-up`, `bat-switch-down`) integrated & verified in `docs/ui-preview/index.html`
  - [x] Design tokens synced across `DESIGN.md`, `.impeccable/design-full.md`, and `.impeccable/design.json`
- **Platform boundary:** Desktop uses `egui` + `wgpu` (`aidadx_ui`); iOS uses native `SwiftUI` (`TICKET-011`) sharing the exact `DESIGN.md` tokens, 7 HiDPI hardware plates, and `aidadx_core::pipeline` semantics.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
