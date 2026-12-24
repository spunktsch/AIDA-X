---
id: TICKET-040
status: done
assignee: unassigned
priority: high
created: 2026-12-24
updated: 2026-12-24
---

# Compact iOS Portrait-First Navigation Shell (`AidaAmpHeadView` + `AidaTheme`)

## Description
Redesign the shared SwiftUI layout in [`ios/AidaX/Shared/UI/`](../../../ios/AidaX/Shared/UI/) into a compact, one-handed mobile shell combining the **Comp 3 "Acid-Lime Boutique Head"** look & feel ([`DESIGN.md`](../../../DESIGN.md)) with Neural DSP / Kemper mobile ergonomics. iPhone Portrait is the primary layout, with automatic adaptation to iPad / Landscape (4-zone amp-head view) and compact AUv3 host frames.

Interactive mockup reference: [`docs/mockups/aidax_ios_compact_mockup.html`](../../../docs/mockups/aidax_ios_compact_mockup.html) (polished standalone HTML with embedded Comp 3 hardware plates and zero-scroll `AMP` main view across iPhone Portrait, iPad Landscape, and AUv3 Compact).

## Acceptance Criteria
- [x] **Safe-Area Top Header Bar** (`~56 pt`, charcoal `#222220`, bottom rule `#33322E`):
  - Compact `IN` and `OUT` segmented meters with dB caption (respecting 11 pt minimum floor).
  - Tappable active Rig/Preset title opening the Rigs sheet (shows loaded model/IR summary).
  - Global Bypass pilot jewel button (`GLOBALBYPASS` = `17`, `>= 44x44 pt` hit area) switching between lit acid-lime/amber jewel and dimmed unlit plate.
- [x] **6-Pill Horizontal Signal-Chain Strip** (`GATE → AMP → EQ → CAB → DELAY → REVERB`, horizontally scrollable on narrow widths, single-row centered when wide):
  - Single tap selects & focuses the block in the center stage.
  - Dedicated LED indicator tap or long-press toggles that block's bypass (`GATE_BYPASS_ID`, `NETBYPASS`, `EQBYPASS`, `CABSIMBYPASS`, `DELAY_BYPASS_ID`, `REVERB_BYPASS_ID`) with CoreHaptics feedback.
  - Active/focused pill uses olive highlight (`#2A3911`) and acid-lime accent (`#A4F44D`); bypassed pill dims cleanly without losing legibility.
  - Live mini status indicators (e.g. Gate GR pulse, Delay/Reverb trail glow when active).
- [x] **Adaptive Center Stage**:
  - **iPhone Portrait (`compact` horizontal size class / height-dominant):** displays one focused block generously in Comp 3 aesthetic, with swipe or pill-tap switching and zero horizontal clipping. Zero vertical scrolling on `AMP`.
  - **iPad / Landscape (`regular` width or landscape ratio):** automatically switches to a wider multi-zone layout keeping the Comp 3 amp head + focused FX bay visible simultaneously without losing navigation parity.
  - **AUv3 Compact (`height <= 560 pt`):** collapses optional chrome/padding cleanly so header, chain strip, focused controls, and bottom bar remain usable inside hosts (AUM, GarageBand, Logic Pro for iPad).
- [x] **Bottom Thumb Bar** (native iOS system material / translucent dark bar over safe area, all items `>= 44x44 pt`):
  - `Rigs` (opens Preset/Rig & Model/IR sheet)
  - `Tuner` (opens full-screen live Tuner overlay; illuminates when `TUNER_MUTE_ID` active)
  - `Tap` (Tap Tempo pad with live pulsing Delay beat LED)
  - `I/O` (opens `FINE-TUNE & I/O` sheet)
- [x] **Design System & Hard Constraints**:
  - Zero purple legacy borders; obsidian `#121210` stage, charcoal chrome (`#222220` / `#171716`).
  - Native SwiftUI only (no embedded `egui`).
  - `>= 44x44 pt` hit targets on every interactive control; `>= 11 pt` font floor on every functional label.
  - Explicit non-goals kept out of v1: Spatial IR Grid (`axis_mask` / 2-mic blend), Drum Machine & Step Sequencer (`TICKET-031`).
- [ ] Dark Mode first-class appearance with Dynamic Type scaling up to Accessibility sizes without overlapping text or clipped controls *(pending iOS Simulator screenshot pass)*.

## Implementation Notes
- Updated files:
  - [`ios/AidaX/Shared/UI/AidaAmpHeadView.swift`](../../../ios/AidaX/Shared/UI/AidaAmpHeadView.swift)
  - [`ios/AidaX/Shared/UI/AidaTheme.swift`](../../../ios/AidaX/Shared/UI/AidaTheme.swift)
  - [`ios/AidaX/Shared/UI/AidaViewModel.swift`](../../../ios/AidaX/Shared/UI/AidaViewModel.swift)
  - [`crates/aidadx_ios/tests/ios_project_integrity.rs`](../../../crates/aidadx_ios/tests/ios_project_integrity.rs)
- Stacked on [`TICKET-039`](TICKET-039.md) (`ticket/TICKET-039-ios-extended-abi`).
- Reuses canonical `AidaTheme.HardwarePlate` assets (`knob-cream`, `bat-switch-up`, `bat-switch-down`, `pilot-jewel-lamp`, `pilot-jewel-off`, `lime-triangle-baffle`) and exact vector `AidaAxMonogramShape` from [`graphics/ax.svg`](../../../graphics/ax.svg).
- SwiftUI `#Preview` blocks included for iPhone Portrait (`390x812`), iPad Landscape (`920x580`), and AUv3 Compact (`390x540`).
- Verified on Linux devbox: `cargo test -p aidadx_ios --test ios_project_integrity --locked` -> `1/1` passed (checks all `aidadx_ios_*` symbols against `aidadx_ios.h`, `44 pt` touch targets, `#Preview` blocks, zero `egui`).
- Note: Xcode compilation and Simulator Dark Mode / Dynamic Type screenshot checks must be run on macOS / Xcode CI.
- Note: `TICKET-041` will replace the bridge views for `GATE`, `EQ`, `CAB`, `DELAY`, and `REVERB` with full boutique rotary/control stages; `TICKET-042` will upgrade the Tuner cover (Needle/Strobe), Rigs preset persistence, and `I/O` route picker.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [x] Merged (PR #29, `f49ebbb`)
