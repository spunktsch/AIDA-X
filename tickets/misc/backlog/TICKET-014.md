---
id: TICKET-014
status: backlog
assignee:
priority: medium
created: 2026-11-01
updated: 2026-12-13
---

# Migrate vector brand assets, 7 HiDPI Comp 3 hardware plates, and fonts for Rust & iOS UIs

## Description
Provide crisp vector brand assets (`graphics/*.svg`), the **7 provenance-embedded Comp 3 HiDPI 3D hardware plates** (`docs/ui-preview/plates/*.png`), and self-hosted fonts (`graphics/fonts/*.woff2`) to the Rust & iOS UI crates (`aidadx_ui`, `aidadx_ios`) and verify the compiled-in default neural model and cabinet IR bundle in `aidadx_core::pipeline::loader`. Per the approved **Comp 3** design (`DESIGN.md` — *"The Acid-Lime Boutique Head"*), AIDA-X uses a Neural-DSP-grade hybrid asset pipeline: pre-rendered HiDPI 3D hardware plates (`amp-head-chassis.png`, `lime-triangle-baffle.png`, `pilot-jewel-lamp.png`, `pilot-jewel-off.png`, delit `knob-cream.png`, `bat-switch-up.png`, `bat-switch-down.png`) composited beneath GPU-rendered silkscreen scales, self-hosted typography, and 60 fps stereo meters—without touching legacy C++ `graphics/png/*` pedal bitmaps.

## Acceptance Criteria
- [x] Default model JSON embedded in core: `tw40_california_clean_deerinkstudios.json` (`crates/aidadx_core/src/pipeline/loader.rs`, `TICKET-005`)
- [x] Default IR WAV embedded in core: `V30-P2-audix-i5-deerinkstudios.wav` (`crates/aidadx_core/src/pipeline/loader.rs`, `TICKET-005`)
- [ ] Canonical SVG vector assets (`graphics/background.svg`, `graphics/ax.svg`, `graphics/gear.svg`) + faceplate fonts in `graphics/fonts/` (`lexend-*.woff2`, `public-sans-*.woff2`, `barlow-condensed-*.woff2`, `jetbrains-mono-*.woff2` or TTF equivalents for `egui`) exposed cleanly to `aidadx_ui` and `aidadx_ios`
- [x] All 7 Comp 3 provenance-embedded HiDPI 3D hardware plates produced and verified in `docs/ui-preview/plates/` (`amp-head-chassis.png`, `lime-triangle-baffle.png`, `pilot-jewel-lamp.png`, `pilot-jewel-off.png`, `knob-cream.png`, `bat-switch-up.png`, `bat-switch-down.png`; `impeccable embed-prompt --scan` = `7 rasters, 0 missing`)
- [ ] Expose the 7 Comp 3 HiDPI hardware plates to `aidadx_ui` (`wgpu` mipmapped textures) and `aidadx_ios` (`SwiftUI` asset catalog) while keeping legacy C++ PNG assets (`graphics/png/*`) untouched on disk solely for the legacy C++/DPF `CMakeLists.txt` build (`build.yml`)
- [ ] Startup resource test verifies embedded assets parse/decode cleanly alongside default model/IR loading
- [ ] Embedded asset byte sizes documented

## Implementation Notes
- `knob-cream.png` (`256x256` RGBA) has its vertical directional shadow neutralized so `aidadx_ui` and `aidadx_ios` can rotate the texture `-135°..+135°` underneath a stationary world-space top-left highlight / bottom-right shadow layer with zero spinning-shadow artifacts.
- Do **not** delete or rename `graphics/png/*` while `CMakeLists.txt` (`build.yml`) still builds the C++ reference targets.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged

## Review 2026-12-13
Default model/IR embedding moved into `aidadx_core::pipeline::loader` (`TICKET-005`). Approved Comp 3 redesign explicitly retains AIDA-X's original acid-lime triangle-mosaic pattern (`graphics/background.svg`) inside the physical amp head's upper baffle alongside `graphics/ax.svg` and self-hosted `Lexend` / `Public Sans` / `Barlow Condensed` / `JetBrains Mono` fonts (`graphics/fonts/`).
