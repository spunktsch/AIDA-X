---
id: TICKET-014
status: backlog
assignee:
priority: medium
created: 2026-11-01
updated: 2026-12-13
---

# Migrate vector brand assets, original triangle-mosaic baffle SVG, and fonts for Rust UIs

## Description
Provide crisp, DPI-independent vector brand assets (`graphics/*.svg`) and self-hosted fonts (`graphics/fonts/*.woff2`) to the Rust UI crates (`aidadx_ui`, `aidadx_ios`) and verify the compiled-in default neural model and cabinet IR bundle in `aidadx_core::pipeline::loader`. Per the approved **Comp 3** design (`DESIGN.md` — *"The Acid-Lime Boutique Head"*), the upper amp-head baffle preserves AIDA-X's original vivid acid-lime low-poly geometric triangle mosaic (`graphics/background.svg` + `graphics/ax.svg`), while rotary knobs, 270° tick scales, chrome bat switches, and tri-color meters render procedurally without rotating legacy C++ PNG knob bitmaps.

## Acceptance Criteria
- [x] Default model JSON embedded in core: `tw40_california_clean_deerinkstudios.json` (`crates/aidadx_core/src/pipeline/loader.rs`, `TICKET-005`)
- [x] Default IR WAV embedded in core: `V30-P2-audix-i5-deerinkstudios.wav` (`crates/aidadx_core/src/pipeline/loader.rs`, `TICKET-005`)
- [ ] Canonical SVG vector assets — specifically `graphics/background.svg` (original acid-lime triangle-mosaic pattern for the Comp 3 upper baffle), `graphics/ax.svg` (centered `AX` emblem), `graphics/knob.svg` (fluted knob silhouette reference), and `graphics/gear.svg` — plus faceplate fonts in `graphics/fonts/` (`lexend-*.woff2`, `public-sans-*.woff2`, `barlow-condensed-*.woff2`, `jetbrains-mono-*.woff2` or TTF equivalents for `egui`) exposed cleanly to `aidadx_ui` and `aidadx_ios`
- [ ] Comp 3 visual reference build & provenance-embedded hardware plates maintained in `docs/ui-preview/` (`plates/amp-head-chassis.png`, `plates/lime-triangle-baffle.png`, `plates/pilot-jewel-lamp.png`) for visual parity regression checks
- [ ] Legacy C++ PNG assets (`graphics/png/*`) kept untouched on disk solely so the legacy C++/DPF `CMakeLists.txt` build (`build.yml`) continues compiling without regression; **not** embedded into Rust plugin/iOS binaries
- [ ] Startup resource test verifies embedded vector assets parse/tessellate cleanly alongside default model/IR loading
- [ ] Embedded asset byte sizes documented

## Implementation Notes
- Keeping `graphics/png/*` out of Rust `include_bytes!` avoids multi-megabyte bitmap duplication and eliminates bilinear blur when rotating knobs on 2x/3x Retina & HiDPI screens.
- Do **not** delete or rename `graphics/png/*` while `CMakeLists.txt` (`build.yml`) still builds the C++ reference targets.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged

## Review 2026-12-13
Default model/IR embedding moved into `aidadx_core::pipeline::loader` (`TICKET-005`). Approved Comp 3 redesign explicitly retains AIDA-X's original acid-lime triangle-mosaic pattern (`graphics/background.svg`) inside the physical amp head's upper baffle alongside `graphics/ax.svg` and self-hosted `Lexend` / `Public Sans` / `Barlow Condensed` / `JetBrains Mono` fonts (`graphics/fonts/`).
