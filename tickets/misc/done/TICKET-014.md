---
id: TICKET-014
status: done
assignee:
priority: medium
created: 2026-11-01
updated: 2026-12-13
---

# Migrate vector brand assets, 7 HiDPI Comp 3 hardware plates, and fonts for Rust & iOS UIs

## Description
Provide crisp vector brand assets (`graphics/*.svg`), the **7 provenance-embedded Comp 3 HiDPI 3D hardware plates** (`docs/ui-preview/plates/*.png`), and self-hosted fonts (`graphics/fonts/*.{ttf,woff2}`) to the Rust & iOS UI crates (`aidadx_ui`, `aidadx_ios`) and verify the compiled-in default neural model and cabinet IR bundle in `aidadx_core::pipeline`. Per the approved **Comp 3** design (`DESIGN.md` — *"The Acid-Lime Boutique Head"*), AIDA-X uses a Neural-DSP-grade hybrid asset pipeline: pre-rendered HiDPI 3D hardware plates (`amp-head-chassis.png`, `lime-triangle-baffle.png`, `pilot-jewel-lamp.png`, `pilot-jewel-off.png`, delit `knob-cream.png`, `bat-switch-up.png`, `bat-switch-down.png`) composited beneath GPU-rendered silkscreen scales, self-hosted typography, and 60 fps stereo meters—without touching legacy C++ `graphics/png/*` pedal bitmaps.

## Acceptance Criteria
- [x] Default model JSON embedded in core: `tw40_california_clean_deerinkstudios.json` (`crates/aidadx_core/src/pipeline/mod.rs` & `loader.rs`, `TICKET-005`)
- [x] Default IR WAV embedded in core: `V30-P2-audix-i5-deerinkstudios.wav` (`crates/aidadx_core/src/pipeline/mod.rs` & `loader.rs`, `TICKET-005`)
- [x] Canonical SVG vector assets (`graphics/background.svg`, `graphics/ax.svg`, `graphics/gear.svg`) + faceplate TrueType (`.ttf`) & optional Web (`.woff2`) fonts in `graphics/fonts/` (`lexend-latin`, `public-sans-latin`, `barlow-condensed-700-latin`, `barlow-condensed-800-latin`, `jetbrains-mono-500-latin`) exposed cleanly to `aidadx_ui::assets` and `aidadx_ios`
- [x] All 7 Comp 3 provenance-embedded HiDPI 3D hardware plates produced and verified in `docs/ui-preview/plates/` (`amp-head-chassis.png`, `lime-triangle-baffle.png`, `pilot-jewel-lamp.png`, `pilot-jewel-off.png`, `knob-cream.png`, `bat-switch-up.png`, `bat-switch-down.png`; `impeccable embed-prompt --scan` = `7 rasters, 0 missing`)
- [x] Expose the 7 Comp 3 HiDPI hardware plates to `aidadx_ui` (RGBA8 PNG decoder + premultiplied-alpha mipmap chain builder for `wgpu`) and `aidadx_ios` (Xcode `Assets.xcassets` + `Fonts/*.ttf` + `Vectors/*.svg` bundle exporter & C-ABI FFI slice accessors) while keeping legacy C++ PNG assets (`graphics/png/*`) untouched on disk solely for the legacy C++/DPF `CMakeLists.txt` build (`build.yml`)
- [x] Startup resource test (`crates/aidadx_ui/tests/startup_resources.rs`, `crates/aidadx_ios/tests/ios_assets.rs`) verifies embedded assets parse/decode cleanly alongside default model/IR loading and enforces legacy `graphics/png/*` exclusion in Rust crates
- [x] Embedded asset byte sizes documented

## Embedded Asset Byte Sizes

| Category | Asset / Path | Format / Dimensions | Exact Size |
|---|---|---|---:|
| **Core Default Model** | `files/tw40_california_clean_deerinkstudios.json` | RTNeural JSON | `162,362 B` (`158.56 KiB`) |
| **Core Default Cabinet IR** | `files/V30-P2-audix-i5-deerinkstudios.wav` | PCM WAV | `24,620 B` (`24.04 KiB`) |
| **3D Hardware Plates (7)** | `docs/ui-preview/plates/amp-head-chassis.png` | `1920×861` RGB PNG | `1,634,198 B` (`1,595.90 KiB`) |
| | `docs/ui-preview/plates/lime-triangle-baffle.png` | `1920×462` RGB PNG | `779,794 B` (`761.52 KiB`) |
| | `docs/ui-preview/plates/pilot-jewel-lamp.png` | `224×224` RGB PNG | `75,801 B` (`74.02 KiB`) |
| | `docs/ui-preview/plates/pilot-jewel-off.png` | `224×224` RGB PNG | `83,777 B` (`81.81 KiB`) |
| | `docs/ui-preview/plates/knob-cream.png` | `256×256` RGBA PNG | `84,341 B` (`82.36 KiB`) |
| | `docs/ui-preview/plates/bat-switch-up.png` | `224×224` RGBA PNG | `81,363 B` (`79.46 KiB`) |
| | `docs/ui-preview/plates/bat-switch-down.png` | `224×224` RGBA PNG | `81,692 B` (`79.78 KiB`) |
| **Canonical SVGs (3)** | `graphics/background.svg` | UTF-8 SVG | `9,236 B` (`9.02 KiB`) |
| | `graphics/ax.svg` | UTF-8 SVG | `1,359 B` (`1.33 KiB`) |
| | `graphics/gear.svg` | UTF-8 SVG | `3,337 B` (`3.26 KiB`) |
| **Native TTF Fonts (5)** | `graphics/fonts/lexend-latin.ttf` | TrueType (`egui` / iOS) | `79,104 B` (`77.25 KiB`) |
| | `graphics/fonts/public-sans-latin.ttf` | TrueType (`egui` / iOS) | `56,616 B` (`55.29 KiB`) |
| | `graphics/fonts/barlow-condensed-700-latin.ttf` | TrueType (`egui` / iOS) | `35,832 B` (`34.99 KiB`) |
| | `graphics/fonts/barlow-condensed-800-latin.ttf` | TrueType (`egui` / iOS) | `35,732 B` (`34.89 KiB`) |
| | `graphics/fonts/jetbrains-mono-500-latin.ttf` | TrueType (`egui` / iOS) | `57,784 B` (`56.43 KiB`) |
| **Opt-in Web WOFF2 (`woff2`)** | `graphics/fonts/*.woff2` (5 subsets, Web/WASM only) | WOFF2 (`default = []`) | `117,856 B` (`115.09 KiB`) |
| **Desktop / iOS UI Bundle Total** | `7 PNGs + 3 SVGs + 5 TTFs` (`woff2` off by default) | — | **`3,099,966 B` (`2.96 MiB`)** |
| **Combined Core + UI Total** | `Core Defaults + Desktop / iOS UI Bundle` | — | **`3,286,948 B` (`3.13 MiB`)** |

## Implementation Notes
- `knob-cream.png` (`256x256` RGBA) has its vertical directional shadow neutralized so `aidadx_ui` and `aidadx_ios` can rotate the texture `-135°..+135°` underneath a stationary world-space top-left highlight / bottom-right shadow layer with zero spinning-shadow artifacts.
- `DecodedRgbaImage::generate_mipmaps()` uses premultiplied-alpha box filtering so transparent cutouts (`knob-cream`, `bat-switch-up`, `bat-switch-down`) never bleed dark background RGB into semi-transparent mip borders on `wgpu`.
- Do **not** delete or rename `graphics/png/*` while `CMakeLists.txt` (`build.yml`) still builds the C++ reference targets; `startup_resources.rs` enforces both that `graphics/png/*` stays on disk and that no Rust crate embeds it.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created (PR #1 `integration/rust-core` -> `main`)
- [x] Merged (into `integration/rust-core`)

## Review 2026-12-13
Implemented `aidadx_ui::assets` and `aidadx_ios` asset catalog & C-ABI bridge (`export_swiftui_bundle`, `aidadx_ios_plate_png`, `aidadx_ios_font_ttf`), added TrueType `.ttf` equivalents decompressed from the self-hosted `.woff2` fonts for `egui`/CoreText, and verified full workspace test suite + `clippy -- -D warnings`.
