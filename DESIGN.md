---
name: AIDA-X
description: Neural-DSP-inspired studio guitar amp-head interface with AIDA-X's original acid-lime triangle-mosaic baffle for desktop plugins (egui/wgpu) and native iOS AUv3/Standalone (SwiftUI)
colors:
  acid-lime: "#9ef902"
  acid-lime-bright: "#cdff05"
  acid-lime-deep: "#8bf700"
  baffle-lime-ground: "#a8e806"
  baffle-ink: "#162406"
  baffle-sub-ink: "#243807"
  meter-green: "#a4f44d"
  meter-yellow: "#f4f14d"
  meter-red: "#f44d50"
  stage-obsidian: "#121210"
  header-charcoal: "#222220"
  footer-charcoal: "#171716"
  bar-border: "#33322e"
  slot-recess: "#181816"
  slot-border: "#3a3934"
  pill-surface: "#1f201d"
  pill-border: "#3e3f39"
  pill-active-olive: "#2a3911"
  faceplate-bronze-dark: "#1c170c"
  faceplate-bronze-warm: "#2a220f"
  knob-cream: "#e5dfd0"
  knob-cream-shadow: "#beb7a3"
  knob-locked: "#7e7a70"
  silkscreen-ivory: "#dbd8ce"
  silkscreen-brass: "#cfc7b2"
  silkscreen-muted: "#a6a59c"
  block-gate: "#f5a623"
  block-amp: "#9ef902"
  block-eq: "#f04e4e"
  block-cab: "#e8dfc8"
  block-delay: "#7ce8ff"
  block-reverb1: "#c77dff"
  block-reverb2: "#4da6ff"
typography:
  display:
    fontFamily: "Lexend, SF Pro Display, system-ui, sans-serif"
    fontSize: "2.5rem"
    fontWeight: 700
    lineHeight: 1.0
    letterSpacing: "0.03em"
  headline:
    fontFamily: "Public Sans, SF Pro Display, system-ui, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 600
    lineHeight: 1.05
    letterSpacing: "0.16em"
  title:
    fontFamily: "Public Sans, Barlow Condensed, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 700
    lineHeight: 1.1
    letterSpacing: "0.08em"
  body:
    fontFamily: "Public Sans, system-ui, -apple-system, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 500
    lineHeight: 1.35
    letterSpacing: "0em"
  label:
    fontFamily: "Public Sans, Barlow Condensed, system-ui, sans-serif"
    fontSize: "0.6875rem"
    fontWeight: 700
    lineHeight: 1.05
    letterSpacing: "0.05em"
  mono:
    fontFamily: "JetBrains Mono, SF Mono, ui-monospace, Menlo, Consolas, monospace"
    fontSize: "0.6875rem"
    fontWeight: 500
    lineHeight: 1.15
    letterSpacing: "0em"
rounded:
  xxs: "2px"
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "10px"
  xl: "14px"
  pill: "9999px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "24px"
components:
  button-chain-node-active:
    backgroundColor: "{colors.pill-active-olive}"
    textColor: "{colors.silkscreen-ivory}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "8px 12px"
  button-chain-node-bypassed:
    backgroundColor: "{colors.footer-charcoal}"
    textColor: "{colors.silkscreen-muted}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "8px 12px"
  button-finetune-toggle:
    backgroundColor: "{colors.pill-surface}"
    textColor: "{colors.silkscreen-ivory}"
    typography: "{typography.label}"
    rounded: "{rounded.xs}"
    padding: "3px 10px"
  card-header-file-slot:
    backgroundColor: "{colors.slot-recess}"
    textColor: "{colors.silkscreen-ivory}"
    typography: "{typography.mono}"
    rounded: "{rounded.xs}"
    height: "32px"
  card-meter-pill:
    backgroundColor: "{colors.pill-surface}"
    textColor: "{colors.silkscreen-ivory}"
    typography: "{typography.mono}"
    rounded: "{rounded.sm}"
    padding: "8px 12px"
---

# Design System: AIDA-X

<!-- impeccable:design-map -->
Name: AIDA-X
Colors: primary: acid-lime #9ef902; secondary: meter-green #a4f44d; neutral: baffle-ink #162406; primary: acid-lime-bright #cdff05; primary: acid-lime-deep #8bf700; primary: baffle-lime-ground #a8e806 (+20 more in the sidecar)
Fonts: Lexend (display); Public Sans (headline, title, body, label); JetBrains Mono (mono)
Spacing: xs 4px, sm 8px, md 12px, lg 16px, xl 24px
Radius: xxs 2px, xs 4px, sm 6px, md 8px, lg 10px, xl 14px, pill 9999px
North Star: "The Acid-Lime Boutique Head"
Rules:
- The No-Purple-Frame Rule. Never render the legacy C++ inverted-lime violet outer window border.
- The Original Triangle-Baffle Rule. Always render AIDA-X's geometric low-poly acid-lime triangle mosaic (`graphics/background.svg`) inside the upper amp-head baffle—never substitute a generic perforated metal grille or visible vacuum tubes.
- (+5 more)
Elevation:
- Signal-Chain Node Shadow: 0 3px 8px rgba(0, 0, 0, 0.52)
- Active Lime Node Highlight: 0 3px 10px rgba(0, 0, 0, 0.58), inset 0 1px 0 rgba(205, 255, 5, 0.28)
- Rotary Skirt & Chrome Bushing Drop: 0 5px 10px rgba(0, 0, 0, 0.78), 0 1px 2px rgba(0, 0, 0, 0.9)
- Mobile Amp-Head Card Elevation: 0 14px 32px rgba(0, 0, 0, 0.65)
Don't:
- Don't render a perforated hex/diamond speaker mesh or glowing vacuum-tube window in place of AIDA-X's acid-lime triangle-mosaic upper baffle.
- Don't reintroduce the legacy C++ inverted-purple outer window border, bundle legacy low-res `graphics/png/*` pedal bitmaps, or bake heavy one-sided shadows directly into rotating knob textures without world-space lighting separation.
- Don't invent non-existent DSP pedals or effects (`NOISE GATE`, `OVERDRIVE`, `REVERB`) in UI labels, tickets, or documentation.
- Don't embed `egui` inside iOS AUv3; iOS uses native `SwiftUI` (`UIHostingController` in `AUViewController`) backed by `DESIGN.md` tokens, the 7 HiDPI hardware plates, and the `aidadx_core::pipeline` C-ABI.
Map: graphics/background.svg
Map: docs/ui-preview/index.html
Map: graphics/fonts/lexend-latin.woff2
Map: graphics/ax.svg
Map: graphics/fonts/public-sans-latin.woff2
Map: graphics/fonts/barlow-condensed-700-latin.woff2
Map: graphics/fonts/jetbrains-mono-500-latin.woff2
Map: docs/ui-preview/
Full: .impeccable/design-full.md (read a section when you need its detail)

## Signal-Chain Block Palette (1:1 MOD Dwarf HMI LED ↔ UI)

Mirrors `mode_aidax.c` on MOD Dwarf (all 7 discrete RGB-LED colors):

| Block | Dwarf RGB-LED | Accent Hex | Active Pill Fill |
| :--- | :--- | :--- | :--- |
| **GATE** | `YELLOW` | `#F5A623` (Amber) | `#2F230C` |
| **NEURAL AMP** | `GREEN` | `#9EF902` (Acid-Lime) | `#2A3911` |
| **TONE EQ** | `RED` | `#F04E4E` (Crimson) | `#311414` |
| **CAB IR** | `WHITE` | `#E8DFC8` (Silkscreen) | `#2A2823` |
| **DELAY** | `CYAN` | `#7CE8FF` (Cyan) | `#12272F` |
| **REVERB 1** (Aether) | `MAGENTA` | `#C77DFF` (Purple/Magenta) | `#271734` |
| **REVERB 2** (Taj Mahal) | `BLUE` | `#4DA6FF` (Cobalt Blue) | `#122336` |
