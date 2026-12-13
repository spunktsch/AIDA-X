---
name: AIDA-X
description: Adaptive boutique neural guitar amp-head interface for desktop plugins (egui/wgpu) and native iOS AUv3/Standalone (SwiftUI)
colors:
  acid-lime: "#9ef902"
  acid-lime-bright: "#cdff05"
  acid-lime-deep: "#8bf700"
  plate-ink: "#122607"
  meter-green: "#a4f44d"
  meter-yellow: "#f4f14d"
  meter-red: "#f44d50"
  tolex-obsidian: "#11100e"
  grille-charcoal: "#13160f"
  oled-olive: "#151c0e"
  faceplate-bronze-dark: "#1c170c"
  faceplate-bronze-warm: "#2a220f"
  faceplate-charcoal: "#151412"
  chassis-trim: "#181612"
  chassis-piping: "#2e291e"
  knob-ivory: "#ecebe6"
  knob-locked: "#8f8d86"
  silkscreen-ivory: "#f3efe4"
  silkscreen-brass: "#b8ae96"
  silkscreen-muted: "#9a9484"
typography:
  display:
    fontFamily: "Barlow Condensed, SF Pro Display, system-ui, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 800
    lineHeight: 1.1
    letterSpacing: "0.04em"
  headline:
    fontFamily: "Barlow Condensed, SF Pro Display, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "0.14em"
  title:
    fontFamily: "Barlow Condensed, system-ui, sans-serif"
    fontSize: "0.75rem"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "0.12em"
  body:
    fontFamily: "system-ui, -apple-system, Segoe UI, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 500
    lineHeight: 1.4
    letterSpacing: "0em"
  label:
    fontFamily: "Barlow Condensed, system-ui, sans-serif"
    fontSize: "0.75rem"
    fontWeight: 700
    lineHeight: 1.15
    letterSpacing: "0.06em"
  mono:
    fontFamily: "JetBrains Mono, SF Mono, ui-monospace, Menlo, Consolas, monospace"
    fontSize: "0.75rem"
    fontWeight: 500
    lineHeight: 1.2
    letterSpacing: "0em"
rounded:
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "12px"
  xl: "16px"
  pill: "9999px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "24px"
components:
  button-bypass-active:
    backgroundColor: "{colors.acid-lime}"
    textColor: "{colors.plate-ink}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "6px 10px"
  button-bypass-muted:
    backgroundColor: "{colors.chassis-trim}"
    textColor: "{colors.silkscreen-muted}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "6px 10px"
  button-drawer-toggle:
    backgroundColor: "{colors.chassis-trim}"
    textColor: "{colors.silkscreen-ivory}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "6px 12px"
    height: "34px"
  card-oled-rig-slot:
    backgroundColor: "{colors.oled-olive}"
    textColor: "{colors.silkscreen-ivory}"
    typography: "{typography.mono}"
    rounded: "{rounded.md}"
    padding: "6px 10px"
    height: "44px"
  card-meter-housing:
    backgroundColor: "{colors.chassis-trim}"
    textColor: "{colors.silkscreen-ivory}"
    typography: "{typography.mono}"
    rounded: "{rounded.sm}"
    padding: "4px 10px"
    width: "168px"
---

# Design System: AIDA-X

<!-- impeccable:design-map -->
Name: AIDA-X
Colors: primary: acid-lime #9ef902; secondary: meter-green #a4f44d; neutral: plate-ink #122607; primary: acid-lime-bright #cdff05; primary: acid-lime-deep #8bf700; secondary: meter-yellow #f4f14d (+14 more in the sidecar)
Fonts: Barlow Condensed (display, headline, title, label); system-ui (body); JetBrains Mono (mono)
Spacing: xs 4px, sm 8px, md 12px, lg 16px, xl 24px
Radius: xs 4px, sm 6px, md 8px, lg 12px, xl 16px, pill 9999px
North Star: "The Acid-Lime Boutique Head"
Rules:
- The No-Purple-Frame Rule. Never render the legacy C++ inverted-lime violet outer window border.
- The Single-Source Meter Rule. Meter bar colors must use `{colors.meter-green}`, `{colors.meter-yellow}`, and `{colors.meter-red}` driven strictly by `aidadx_core::pipeline::MeterBallistics` (`0 / -3 / -6 dB` hysteresis), never ad-hoc UI thresholds.
- The Warm-Metal Neutral Rule. Secondary text and borders on the faceplate are tinted warm brass/ivory (`{colors.silkscreen-brass}`, `{colors.chassis-piping}`), never cold blue-slate gray.
- (+3 more)
Elevation:
- Cabinet Shell Elevation: 0 24px 52px rgba(0, 0, 0, 0.65), inset 0 1px 0 rgba(255, 250, 230, 0.14)
- Grille Chamber Recess: inset 0 6px 16px rgba(0, 0, 0, 0.84)
- Anodized Plate Mount: 0 6px 16px rgba(0, 0, 0, 0.52), inset 0 1px 0 rgba(255, 255, 255, 0.58)
- OLED Bay Inset: inset 0 2px 6px rgba(0, 0, 0, 0.86)
- Jewel Pilot Lamp Lit: 0 2px 9px rgba(164, 244, 77, 0.68)
Don't:
- Don't reintroduce the legacy inverted-purple outer window gradient or raster `knob.png` / `scale.png` bitmap rotation.
- Don't hard-code parameter ranges, default values, or meter dB thresholds inside `aidadx_ui` or Swift views.
- Don't hide primary amp knobs (`INPUT`, `PARAM 1/2`, `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE`, `OUTPUT`) or Amp/Cab slots inside tabs or sub-pages.
- Don't embed `egui` inside iOS AUv3; iOS uses native `SwiftUI` (`UIHostingController` in `AUViewController`) backed by the same `DESIGN.md` tokens and `aidadx_core::pipeline` C-ABI.
Map: graphics/fonts/barlow-condensed-700-latin.woff2
Map: graphics/ax.svg
Map: graphics/fonts/jetbrains-mono-500-latin.woff2
Map: graphics/knob.svg
Map: DESIGN.md
Full: .impeccable/design-full.md (read a section when you need its detail)
