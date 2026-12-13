---
id: TICKET-006
status: done
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-13
---

# Implement wgpu + egui rendering backend with Comp 3 Neural-DSP amp-head layout

## Description
Set up hardware-accelerated desktop rendering in `aidadx_ui` (`egui` + `wgpu`) implementing the approved **Comp 3 AIDA-X Amp-Head Design System** (`DESIGN.md` — *"The Acid-Lime Boutique Head"*, visual reference `docs/ui-preview/index.html` & `.impeccable/mocks/comp-3.png`). Replaces the legacy C++ violet-framed pedal card with a Neural-DSP-inspired studio guitar amp-head stage: slim top file-loader header, centered interactive signal-chain node strip, physical black-tolex amp-head cabinet featuring AIDA-X's original vivid acid-lime low-poly geometric triangle mosaic (`graphics/background.svg`) on the upper baffle above a 5-section brushed warm-bronze control faceplate, and a slim bottom `FINE-TUNE` studio trim bar.

## Acceptance Criteria
- [x] `aidadx_ui` crate with `egui` + `wgpu` rendering (depends on `aidadx_core` only; zero `nih_plug` dependency)
- [x] `16:9` Studio Amp-Head stage (`1120x630` / `1280x720` logical default, `960x540` min resizable floor, proportional DPI-aware scaling via `egui::Context::pixels_per_point()`) on dark studio charcoal ground (`#121210`) — **no legacy purple outer window border**
- [x] **Zone 1 — Top Studio Utility Header:** `AIDA-X · NEURAL GUITAR AMP` brand lockup on the left, recessed `.json` Neural Model selector slot (dropdown + `>` stepper + explicit folder `LOAD` button), recessed `.wav`/`.flac` Cabinet IR selector slot (dropdown + `<` `>` steppers + folder `LOAD`), and host sample-rate / format utility readout on the right
- [x] **Zone 2 — Centered Interactive Signal-Chain Strip:** Horizontal acid-lime signal connector wire linking 5 hardware pills: `IN` live tri-color peak meter (`dB` + bar) -> `NEURAL AMP` (`NETBYPASS` toggle pill) -> `TONE EQ` (`EQBYPASS` toggle pill indicating `POST`/`PRE`) -> `CAB IR` (`CABSIMBYPASS` toggle pill) -> `OUT` live tri-color peak meter (`dB` + bar)
- [x] **Zone 3 — Physical Black-Tolex Amp-Head Cabinet:** Sculpted black textured tolex enclosure (`#141311`) with top leather carry handle, matte corner protectors, and lower-right riveted gunmetal `AIDA-X` nameplate:
  - **Upper Recessed Baffle:** Full-width original AIDA-X vivid acid-lime low-poly geometric triangle mosaic (`graphics/background.svg`, `#8bf700`..`#cdff05`, *no* hex/diamond mesh grille) with dark inner bevel/vignette and centered dark forest-black (`#162406`) `AX` (`graphics/ax.svg`) + `AIDA DSP` + `AI CRAFTED TONE`
  - **Lower 5-Section Brushed Warm-Bronze Faceplate (`#1c170c` -> `#2a220f`):** `POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, and `MASTER` framed by thin brass vertical dividers and horizontal header rules
- [x] **Zone 4 — Bottom `FINE-TUNE` Studio Trim Bar (`#171716`):** Rule-framed centered `FINE-TUNE` title above AIDA-X's **7 real `aidadx_core::pipeline` trim parameters** (`EQ STAGE` = `EQBYPASS`, `DC 35 HZ` = `DCBLOCKER`, `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ALIAS` = `ANTIALIASING` displaying `"Off"` at `0.0%`) plus bottom-right `v<Version>` stamp (do **not** expose non-existent `NOISE GATE / OVERDRIVE / REVERB` placeholders from the raw AI comp)
- [x] Self-hosted typography (`Lexend`, `Public Sans`, `Barlow Condensed`, and `JetBrains Mono` tabular numerals from `graphics/fonts/`) with `>= 11px` functional UI text floor
- [x] Shared `UiModel`/view-model reading `aidadx_core::pipeline::PARAMETERS` + `EngineOutputs` + `MeterBallistics`, covered by headless unit tests (no GPU required)

## Implementation Notes
- Normative visual tokens live in root `DESIGN.md` and `.impeccable/design.json`; interactive reference implementation lives in `docs/ui-preview/index.html` (`styles.css`, `app.js`, and 7 provenance-embedded HiDPI 3D hardware plates in `docs/ui-preview/plates/`).
- Implemented in `crates/aidadx_ui/src/`:
  - `theme.rs`: `DESIGN.md` sRGB tokens and `StageLayout` (`1280x720` default, `960x540` min floor, `11px` silkscreen font floor).
  - `model.rs`: host-agnostic `UiModel` + `ParamEditSink` backed strictly by `aidadx_core::pipeline` (`PARAMETERS`, `ParamSnapshot`, `EngineOutputs`, `MeterBallistics`), testable headless under `--no-default-features`.
  - `app.rs`: `AidaUiApp` + `install_aida_fonts` + `PlateTextureSet` rendering all 4 Comp 3 zones, rotated `egui::Mesh` 3D Bakelite knobs with stationary world-space lighting, silkscreened radial scales/stroke numerals, 3D hex-nut bat switches, faceted pilot jewel, and 12-segment stereo L/R peak meters.
  - `backend.rs`: `WgpuUiBackend` (`wgpu 23` + `egui-wgpu 0.30`) uploading all 7 plates as gamma-premultiplied multi-level trilinear-mipmapped `Rgba8UnormSrgb` GPU textures, supporting both surface views (`render_to_view`) and headless GPU offscreen rendering (`render_offscreen_rgba`).

## Audit 2026-11-07
Branch `ticket-006-wgpu-egui-backend` (commit b2c1a9c) changes the **C++/DPF** code (src/wgpu-egui/*.cpp + egui/wgpu-native submodules) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Update 2026-12-13 — Approved Comp 3 Redesign & Rust Implementation (`aidadx_ui`)
- **Core contract (`TICKET-005` done):** Bound all labels, ranges, defaults, units, and enums to `aidadx_core::pipeline::PARAMETERS` (`params.rs`), values to `ParamSnapshot`, and 60 fps meters & `ModelInputSize` to `Arc<EngineOutputs>` (`outputs.rs`) + `MeterBallistics` (`meter.rs`).
- **Comp 3 visual contract & `egui`+`wgpu` backend implemented:**
  - [x] Neural-DSP-style black-tolex amp head with top leather handle + original AIDA-X acid-lime triangle-mosaic upper baffle (`graphics/background.svg` / `plates/lime-triangle-baffle.png`) approved by user (`Comp 3`)
  - [x] All 7 photorealistic HiDPI hardware plates uploaded as trilinear-mipmapped `wgpu` textures and verified at `1.0x` (`1280x720`) and `1.5x` HiDPI (`1920x1080`) in `crates/aidadx_ui/tests/wgpu_comp3_render.rs`
  - [x] Headless `UiModel` & `StageLayout` tests verified without GPU (`crates/aidadx_ui/tests/ui_model_headless.rs`)
- **Platform boundary:** Desktop uses `egui` + `wgpu` (`aidadx_ui`); iOS (`aidadx_ios`, `default-features = false`) shares `assets`, `theme`, and `model` without pulling `egui` or `wgpu` onto iOS.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created (PR #1 `integration/rust-core` -> `main`)
- [x] Merged (into `integration/rust-core`)
