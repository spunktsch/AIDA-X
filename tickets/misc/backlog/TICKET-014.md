---
id: TICKET-014
status: backlog
assignee:
priority: medium
created: 2026-11-01
updated: 2026-12-12
---

# Migrate vector brand assets and verify embedded default model/IR bundle

## Description
Provide crisp, DPI-independent vector brand assets (`graphics/*.svg`) to the Rust UI crates (`aidadx_ui`, `aidadx_ios`) and verify the compiled-in default neural model and cabinet IR bundle in `aidadx_core::pipeline::loader`. Per `DESIGN.md` (*"The Acid-Lime Boutique Head"*), rotary knobs, 270° tick scales, switches, meters, tolex, grille mesh, and brushed-bronze faceplates are rendered **procedurally as vector geometry** rather than rotating legacy PNG bitmaps.

## Acceptance Criteria
- [x] Default model JSON embedded in core: `tw40_california_clean_deerinkstudios.json` (`crates/aidadx_core/src/pipeline/loader.rs`, `TICKET-005`)
- [x] Default IR WAV embedded in core: `V30-P2-audix-i5-deerinkstudios.wav` (`crates/aidadx_core/src/pipeline/loader.rs`, `TICKET-005`)
- [ ] Canonical SVG vector assets (`graphics/ax.svg`, `graphics/ax-amp.svg`, `graphics/ax-cab.svg`, `graphics/gear.svg`, `graphics/knob.svg`) and faceplate fonts (`graphics/fonts/barlow-condensed-*.woff2`, `graphics/fonts/jetbrains-mono-*.woff2` or corresponding TTFs for `egui`) embedded/exposed for `aidadx_ui` and `aidadx_ios`
- [ ] Legacy C++ PNG assets (`graphics/png/*`) kept untouched on disk solely so the legacy C++/DPF `CMakeLists.txt` build (`build.yml`) continues compiling without regression; **not** embedded into Rust plugin/iOS binaries
- [ ] Startup resource test verifies embedded vector assets parse/tessellate cleanly alongside default model/IR loading
- [ ] Embedded asset byte sizes documented

## Implementation Notes
- Keeping `graphics/png/*` out of Rust `include_bytes!` avoids multi-megabyte bitmap duplication and eliminates bilinear blur when rotating knobs on 2x/3x Retina & HiDPI screens (`DESIGN.md` -> *Vector-First HiDPI Rendering*).
- Do **not** delete or rename `graphics/png/*` while `CMakeLists.txt` (`build.yml`) still builds the C++ reference targets.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged

## Review 2026-12-12
Default model/IR embedding moved into `aidadx_core::pipeline::loader` (`TICKET-005`). `DESIGN.md` finalized vector-first rendering: Rust UIs consume only lightweight vector paths from `graphics/*.svg` (~11 KB total) plus procedural `egui::Painter` / SwiftUI `Canvas` drawing; legacy `graphics/png/*` remain in place only for C++ CI compatibility.
