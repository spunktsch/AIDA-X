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

## Overview

**Creative North Star: "The Acid-Lime Boutique Head"**

AIDA-X frames its neural guitar amplifier and cabinet IR engine as a photorealistic Neural-DSP-grade studio amp head resting on a dark studio stage (`{colors.stage-obsidian}`), while preserving the unmistakable high-voltage acid-lime triangle-mosaic signature (`graphics/background.svg`) and warm dark-bronze faceplate palette of the original AIDA-X plugin. Rather than floating inside the legacy C++ inverted-purple window frame or hiding behind generic mesh grilles, the physical black-tolex amp head with its stitched top leather carry handle and corner protectors anchors the center of a `16:9` studio viewport, flanked above by a slim file-loader utility bar and interactive signal-chain node strip, and below by a dedicated `FINE-TUNE` engineering trim bar.

Every spatial decision serves immediate studio and live playability. At the top, dedicated `.json` Neural Model and `.wav`/`.flac` Cabinet IR slots plus the centered `IN -> NEURAL AMP -> TONE EQ -> CAB IR -> OUT` signal-chain strip expose active captures, stage bypasses, and 60 fps tri-color I/O peak meters at a glance. Across the lower warm-bronze faceplate, five left-to-right hardware sections (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`) present the faceted emerald power jewel, three 3D machined chrome bat switches (`ON/BYP`, `PRE/POST`, `PEAK/BP`), and nine sculpted cream-ivory fluted Bakelite knobs (`INPUT`, conditional `PARAM 1` & `PARAM 2`, `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE`, `OUTPUT`). Beneath the cabinet, the slim `FINE-TUNE` bar keeps AIDA-X's seven secondary DSP parameters (`EQBYPASS`, `DCBLOCKER`, `BFREQ`, `MFREQ`, `MIDQ`, `TFREQ`, `ANTIALIASING`) immediately reachable without cluttering the primary amp controls.

Across desktop (`egui` + `wgpu` in `aidadx_ui`), the interactive HTML/CSS/JS reference (`docs/ui-preview/index.html`), and native iOS (`SwiftUI` in `aidadx_ios`), tokens, hardware metaphors, and `aidadx_core::pipeline` bindings are 100% shared while layout topology adapts cleanly between `16:9` landscape and single-column portrait touch views.

**Key Characteristics:**
- **Neural-DSP Studio Amp-Head Stage:** Physical black-tolex head cabinet with leather carry handle, matte corner protectors, and riveted lower-right `AIDA-X` metal badge framed between slim top/bottom studio utility bars—zero legacy purple window frame.
- **Original Acid-Lime Triangle-Mosaic Baffle:** Upper recessed cabinet baffle showcases AIDA-X's canonical vivid acid-lime low-poly geometric triangle mosaic (`graphics/background.svg`, `{colors.acid-lime-deep}` to `{colors.acid-lime-bright}`) with dark edge beveling and centered forest-black `AX / AIDA DSP / AI CRAFTED TONE` branding—never a generic hex or diamond speaker mesh.
- **Top File Slots & Interactive Signal-Chain Strip:** Top header houses `.json` model and `.wav`/`.flac` IR selectors with `<`/`>` steppers and folder `LOAD` triggers above a centered `IN -> NEURAL AMP -> TONE EQ -> CAB IR -> OUT` signal-flow rail with live tri-color peak meters.
- **5-Section Brushed Warm-Bronze Faceplate:** `POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, and `MASTER` align 9 cream-ivory fluted rotary dials, 3 chrome hex-nut bat switches, and the faceted green pilot jewel in signal-flow order.
- **Non-Reflowing Conditional Neural Knobs:** `PARAM 1` and `PARAM 2` (`0.00..1.00`) stay anchored in `NEURAL`, unlocking or locking (`{colors.knob-locked}`) dynamically from `EngineOutputs::model_input_size()` (`ModelInputSize`).
- **7-Parameter Bottom Fine-Tune Bar:** Slim bottom studio trim strip exposes `EQ STAGE` (`EQBYPASS`), `DC 35 HZ` (`DCBLOCKER`), `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, and `ALIAS` (`ANTIALIASING`, `"Off"` at `0.0%`) directly from `aidadx_core::pipeline::PARAMETERS`.

## Colors

Dark studio cabinet materials (pebbled obsidian tolex, charcoal utility bars, warm dark-bronze anodized aluminum, cream Bakelite knobs, machined chrome switches) contrast against the high-energy acid-lime triangle-mosaic upper baffle and canonical tri-color studio peak meters.

### Primary
- **Acid Lime Mosaic** (`{colors.acid-lime}`, spanning `{colors.acid-lime-deep}` to `{colors.acid-lime-bright}` over `{colors.baffle-lime-ground}`): Signature low-poly geometric triangle baffle, active signal-chain node borders, signal connector wire, and active `FINE-TUNE` LED dots.
- **Baffle Forest Ink** (`{colors.baffle-ink}` and `{colors.baffle-sub-ink}`): Deep forest-black emblem and display typography (`AX`, `AIDA DSP`, `AI CRAFTED TONE`) printed over the acid-lime triangle baffle (`>= 7.5:1` contrast).

### Secondary
- **Meter Safe Green** (`{colors.meter-green}`): Safe operating zone (`< -3 dB` and recovery `< -6 dB`), active pilot jewel lamp core, and illuminated rotary dial ticks (`MeterColor::Green` in `meter.rs`).
- **Meter Headroom Yellow** (`{colors.meter-yellow}`): Peak meter warning zone (`-3 dB .. 0 dB`, `MeterColor::Yellow` in `meter.rs`).
- **Meter Clip Red** (`{colors.meter-red}`): Peak meter `>= 0 dB` clipping state (`MeterColor::Red` in `meter.rs`, held by hysteresis until signal drops below `-3 dB` / `-6 dB`).

### Neutral
- **Studio Stage Obsidian** (`{colors.stage-obsidian}`): Ambient studio backdrop surrounding the amp head and signal-chain rail.
- **Utility Bar Charcoal** (`{colors.header-charcoal}` top header, `{colors.footer-charcoal}` bottom `FINE-TUNE` bar, `{colors.bar-border}` rules): Slim studio chrome framing the top file loaders and bottom trim controls.
- **Recessed File Slot & Node Pill** (`{colors.slot-recess}` / `{colors.slot-border}`, `{colors.pill-surface}` / `{colors.pill-border}`, `{colors.pill-active-olive}`): Recessed `.json`/`.wav` dropdown housings and interactive signal-chain stage pills.
- **Brushed Warm-Bronze Faceplate** (`{colors.faceplate-bronze-dark}` -> `{colors.faceplate-bronze-warm}`): Recessed lower control panel preserving the warm metallic bronze identity of AIDA-X (`rgb(28,23,12)` -> `rgb(42,34,15)`).
- **Fluted Cream Knob Cap** (`{colors.knob-cream}` highlighted to `{colors.knob-cream-shadow}` flutes; `{colors.knob-locked}` when `PARAM 1`/`PARAM 2` is locked): Tactile vintage-boutique rotary amp dial caps.
- **Silkscreen Ivory & Brass** (`{colors.silkscreen-ivory}` knob labels and active switch poles, `{colors.silkscreen-brass}` faceplate section headers, `{colors.silkscreen-muted}` inactive switch poles and secondary captions): Warm off-white and brass legends (`>= 4.8:1` contrast).

### Named Rules
**The No-Purple-Frame Rule.** Never render the legacy C++ inverted-lime violet outer window border. The dark studio stage (`{colors.stage-obsidian}`) and black-tolex amp cabinet form the entire visual field.

**The Original Triangle-Baffle Rule.** Always render AIDA-X's geometric low-poly acid-lime triangle mosaic (`graphics/background.svg`) inside the upper amp-head baffle—never substitute a generic perforated metal grille or visible vacuum tubes.

**The Single-Source Meter Rule.** Meter bar and LED colors must use `{colors.meter-green}`, `{colors.meter-yellow}`, and `{colors.meter-red}` driven strictly by `aidadx_core::pipeline::MeterBallistics` (`0 / -3 / -6 dB` hysteresis), never ad-hoc UI thresholds.

**The Warm-Metal Neutral Rule.** Faceplate typography, ticks, and borders are tinted warm ivory and brass (`{colors.silkscreen-ivory}`, `{colors.silkscreen-brass}`), never cold blue-slate gray.

## Typography

**Display Brand Font:** Lexend (`graphics/fonts/lexend-latin.woff2`, weights `600`–`800`, fallback `SF Pro Display, system-ui`) alongside vector `AX` (`graphics/ax.svg`)
**Faceplate & Studio UI Font:** Public Sans (`graphics/fonts/public-sans-latin.woff2`, weights `500`–`700`) and Barlow Condensed (`graphics/fonts/barlow-condensed-700-latin.woff2` for condensed trim headers)
**Telemetry & Filename Mono Font:** JetBrains Mono (`graphics/fonts/jetbrains-mono-500-latin.woff2`) / SF Mono (`ui-monospace`, `tabular-nums`)

**Character:** Wide geometric display authority (`Lexend` on `AIDA-X` and `AIDA DSP`) pairs with crisp silkscreened hardware labels (`Public Sans` uppercase, `>= 11px` floor) and zero-jitter tabular monospace readouts (`JetBrains Mono`) reserved strictly for dB/Hz/Q values and `.json`/`.wav`/`.flac` filenames.

### Hierarchy
- **Display** (`700`, `2.5rem` / `40px` at `1440px` stage, line-height `1.0`, tracking `0.03em`, uppercase): `AIDA DSP` centered below `AX` on the acid-lime triangle baffle (`1.85cqw` / `~26px` on top-bar `AIDA-X` wordmark).
- **Headline** (`600`, `1.25rem` / `20px`, line-height `1.05`, tracking `0.16em`, uppercase): `AI CRAFTED TONE` subtitle on the acid-lime baffle.
- **Title** (`700`, `0.875rem` / `14px`, line-height `1.1`, tracking `0.08em`, uppercase): Silkscreened faceplate section headers (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`) and riveted `AIDA-X` cabinet badge.
- **Body** (`500`, `0.8125rem` / `13px`, line-height `1.35`): Mobile/iOS touch loader rows and native settings sheets.
- **Label** (`700`, `0.6875rem` / `11px` floor, line-height `1.05`, tracking `0.05em`, uppercase, single-line `nowrap`): Knob names (`INPUT`, `PARAM 1`, `BASS`, `OUTPUT`), switch poles (`ON`/`BYP`, `PRE`/`POST`, `PEAK`/`BP`), signal-chain nodes, and `FINE-TUNE` trim captions.
- **Mono** (`500`, `0.6875rem` / `11px` floor, line-height `1.15`, `font-variant-numeric: tabular-nums`): Live rotary/trim readouts (`0.0 dB`, `0.46`, `750 Hz`, `Off`), peak meter dB readouts (`-12.4 dB`, `-inf dB`), sample-rate telemetry, and `.json`/`.wav`/`.flac` filenames.

### Named Rules
**The Tabular Telemetry Rule.** Every numeric readout (knob values, Hz/Q/% trims, meter dB values) must enforce `tabular-nums` monospace rendering so dragging a control or animating a 60 fps meter never shifts layout by 1 pixel. Monospace is never used decoratively on version stamps or section titles.

**The 11px Silkscreen Floor Rule.** Functional UI labels, switch poles, and numeric readouts never drop below `11px` (`11pt` on iOS) and never wrap onto two lines on the faceplate.

## Layout

### Desktop Plugin & Standalone (`egui` + `wgpu`, `TICKET-006`, Reference `docs/ui-preview/index.html`)
- **Aspect & Dimensions:** `16:9` studio stage (`1120 × 630` / `1280 × 720` logical default, `960 × 540` minimum resizable floor, verified up to `1440 × 900+` with `1.0x`–`3.0x` HiDPI scaling).
- **Four Horizontal Bands:**
  1. **Zone 1 — Top Studio Utility Header (`~6.1%` height):** Left `AIDA-X NEURAL GUITAR AMP` lockup; `.json` Neural Model slot (`dropdown` + `>` + folder `LOAD`); `.wav`/`.flac` Cabinet IR slot (`dropdown` + `<` `>` + folder `LOAD`); right host status & reset utility.
  2. **Zone 2 — Centered Signal-Chain Strip (`~6.1%` height):** Acid-lime horizontal signal wire connecting `IN` meter pill -> `NEURAL AMP` (`NETBYPASS`) -> `TONE EQ` (`EQBYPASS`) -> `CAB IR` (`CABSIMBYPASS`) -> `OUT` meter pill.
  3. **Zone 3 — Physical Black-Tolex Amp-Head Cabinet (`~76%` height, `95.2%` width):**
     - **Upper Recessed Acid-Lime Triangle Baffle (`50%` of cabinet):** Full-width `graphics/background.svg` triangle mosaic + centered `AX` (`graphics/ax.svg`), `AIDA DSP`, and `AI CRAFTED TONE` (dimming subtly when `GLOBALBYPASS` is bypassed).
     - **Lower 5-Section Brushed Warm-Bronze Faceplate:**
       - `POWER & INPUT`: Faceted green pilot jewel + `ON`/`BYP` chrome bat switch (`GLOBALBYPASS`) + `INPUT` knob (`INLEVEL`).
       - `NEURAL`: `PARAM 1` + `PARAM 2` knobs (`0.00..1.00`, locked/unlocked by `ModelInputSize`) + `PRE`/`POST` chrome bat switch (`EQPOS`).
       - `TONE STACK`: `BASS`, `MID`, `TREBLE` knobs.
       - `POWER AMP`: `DEPTH`, `PRESENCE` knobs.
       - `MASTER`: `OUTPUT` knob (`OUTLEVEL`) + `PEAK`/`BP` chrome bat switch (`MTYPE`).
     - **Lower-Right Tolex Rail:** Riveted gunmetal `AIDA-X` cabinet nameplate.
  4. **Zone 4 — Bottom `FINE-TUNE` Studio Trim Bar (`~7.7%` height):** Centered rule-framed `FINE-TUNE` heading above `EQ STAGE` (`EQBYPASS`), `DC 35 HZ` (`DCBLOCKER`), `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, and `ALIAS` (`ANTIALIASING`) + bottom-right `v<Version>` label.

### iOS AUv3 & Standalone (`SwiftUI`, `TICKET-011`)
Adapts layout topology by `horizontalSizeClass` and orientation—never by shrinking the `16:9` desktop stage onto a narrow portrait screen:
- **Regular / Landscape (`iPad` & `iPhone Landscape`):** Renders the full 4-zone Comp 3 Amp-Head stage with `>= 44×44 pt` touch hit targets and safe-area insets.
- **Compact Portrait (`iPhone Portrait` & narrow AUv3 slots, reference `390 × 844` in `docs/ui-preview/`):** Reflows into a single-column vertical amp-head stack with zero horizontal overflow:
  1. Stacked full-width `.json` Model & `.wav`/`.flac` IR loader bars (`44pt` height, `44×44 pt` `<`, `>`, and `LOAD` buttons).
  2. 2-row interactive Signal-Chain & `IN`/`OUT` Peak Meter grid.
  3. Compact acid-lime triangle-mosaic `AX / AIDA DSP / AI CRAFTED TONE` baffle card above a 3-column touch faceplate grid (`62pt` rotary dials with `>= 60×92 pt` hit boxes, faceted jewel, and chrome bat switches).
  4. Full-width 7-parameter `FINE-TUNE` trim panel (inline or native `.medium`-detent SwiftUI `.sheet`).

## Elevation & Depth

Depth is architectural and top-lit: the black-tolex cabinet shell projects from the dark studio wall with grounded vertical drop shadows, the acid-lime triangle baffle and lower bronze faceplate sit physically recessed inside molded cabinet bevels, and the cream fluted knobs and chrome bat levers cast tight downward shadows onto the brushed bronze metal.

### Shadow Vocabulary
- **Signal-Chain Node Shadow** (`0 3px 8px rgba(0, 0, 0, 0.52)`): Lifts interactive signal-chain pills slightly off the dark studio stage.
- **Active Lime Node Highlight** (`0 3px 10px rgba(0, 0, 0, 0.58), inset 0 1px 0 rgba(205, 255, 5, 0.28)`): Top specular catch-light on engaged `NEURAL AMP`, `TONE EQ`, and `CAB IR` stage pills.
- **Rotary Skirt & Chrome Bushing Drop** (`0 5px 10px rgba(0, 0, 0, 0.78), 0 1px 2px rgba(0, 0, 0, 0.9)`): Grounds 3D cream fluted knobs and machined chrome switch bushings onto the brushed bronze faceplate.
- **Mobile Amp-Head Card Elevation** (`0 14px 32px rgba(0, 0, 0, 0.65)`): Frames the compact portrait faceplate enclosure.

### Named Rules
**The Offset-Shadow Realism Rule.** Every shadow carries a downward vertical offset mimicking overhead studio lighting—never zero-offset neon glow halos around buttons, text, or cards.

## Shapes

- **Studio Utility Slots & Node Pills:** Tight `4px`–`6px` precision instrument corners (`{rounded.xs}` for header file slots and `FINE-TUNE` toggles, `{rounded.sm}` for signal-chain pills).
- **Amp-Head Enclosure & Baffle:** Concentric molded tolex corners (`{rounded.xl}` `14px` mobile shell containing `{rounded.md}` `8px` recessed acid-lime triangle baffle; desktop renders `docs/ui-preview/plates/amp-head-chassis.png` and `docs/ui-preview/plates/lime-triangle-baffle.png`).
- **Two-Tier 7-Scallop Cream Bakelite Knobs:** Smooth circular cream-ivory lower skirt collar with 12 o'clock black `▲` index mark topped by a raised 7-scallop fluted star grip cap and inlaid dark pointer slot (`docs/ui-preview/plates/knob-cream.png`, `256×256` RGBA delit for uniform 360° rotation beneath a stationary world-space top-left studio lighting overlay) sweeping `-135°..+135°` (`270°` arc) inside 11 silkscreened radial vector tick marks.
- **6-Sided Hex-Nut Chrome Bat Switches & Faceted Pilot Jewel:** CNC-brushed 6-sided point-up hexagonal steel mounting nut and concentric turned collar framing a foreshortened chrome ball-tip bat lever (`docs/ui-preview/plates/bat-switch-up.png` and `docs/ui-preview/plates/bat-switch-down.png`, `224×224` RGBA), paired in `POWER & INPUT` with the pixel-registered faceted emerald crystal pilot jewel (`docs/ui-preview/plates/pilot-jewel-lamp.png` when active, `docs/ui-preview/plates/pilot-jewel-off.png` when bypassed).

## Components

### Buttons
- **Signal-Chain Stage Pill (`NEURAL AMP`, `TONE EQ`, `CAB IR`):** `{rounded.sm}` (`6px`), `padding: 8px 12px`; active state uses `{colors.pill-active-olive}` fill with `{colors.acid-lime}` border and `{colors.silkscreen-ivory}` uppercase label; bypassed state drops to `{colors.footer-charcoal}` with `{colors.silkscreen-muted}` strikethrough text.
- **Fine-Tune LED Toggle (`EQ STAGE`, `DC 35 HZ`):** `{rounded.xs}` (`4px`), `padding: 3px 10px`, `{colors.pill-surface}` ground with `6px` circular indicator dot lighting in `{colors.acid-lime}` when active.

### Cards / Containers
- **Header File-Loader Slot (`AidaHeaderFileSlot`):** `{rounded.xs}` (`4px`), `{colors.slot-recess}` background, `1px` `{colors.slot-border}` border; combines `{typography.mono}` filename dropdown, `<`/`>` preset steppers, and folder `LOAD` icon button.
- **Signal-Chain Peak Meter Pill (`AidaMeter`):** `{rounded.sm}` (`6px`), `{colors.pill-surface}` housing containing status LED, `IN`/`OUT` tag, tabular `{typography.mono}` dB readout, and recessed `#10100e` horizontal segmented stereo L/R tri-color level bars.

### Inputs / Fields
- **Chrome Bat Toggle Switch (`AidaBatSwitch`):** Displays both uppercase pole labels (`ON`/`BYP`, `PRE`/`POST`, `PEAK`/`BP`) permanently above and below the 3D hex-nut switch plate (`bat-switch-up.png` / `bat-switch-down.png`); active pole illuminates in `{colors.silkscreen-ivory}` while the preloaded switch plate snaps toward the active pole.
- **Fine-Tune Precision Trim Slider:** Compact horizontal track (`4px` height, `{rounded.xs}`) with rectangular `{colors.silkscreen-brass}` fader cap and live right-aligned tabular `{typography.mono}` value readout (`305 Hz`, `0.71`, `66%`, `Off`).

### Navigation
- **Single-Screen Signal-Flow Architecture:** Zero multi-page tabs or hidden sub-menus. Model/IR switching lives permanently in the top utility bar, stage bypasses live in the signal-chain strip, primary tone controls live on the 5-section faceplate, and the 7 secondary DSP trims live in the bottom `FINE-TUNE` bar.

### Cream Fluted Amp Knob (`AidaKnob`)
- **Geometry & Interaction:** Two-tier cream-ivory Bakelite HiDPI plate (`knob-cream.png`) rotating `-135°..+135°` inside 11 fixed silkscreened radial vector ticks and stroke numerals (`0 / 5 / 10` on `INPUT` & `OUTPUT`, `0` on `TONE STACK`), topped by a stationary world-space directional studio highlight/shadow overlay so lighting never spins with the rotor. Supports vertical pointer drag, `Shift`-drag fine precision (`0.2x`), mouse wheel, keyboard arrows, and double-click/double-tap reset to `ParamDescriptor::default`. Displays `"LOCKED"` with desaturated `{colors.knob-locked}` treatment when `ModelInputSize` disables `PARAM 1` or `PARAM 2`.

## Do's and Don'ts

### Do:
- **Do** combine the 7 provenance-embedded HiDPI 3D hardware plates (`docs/ui-preview/plates/{amp-head-chassis,lime-triangle-baffle,pilot-jewel-lamp,pilot-jewel-off,knob-cream,bat-switch-up,bat-switch-down}.png`) with crisp GPU-rendered vector scales, typography, and 60 fps segmented meters—keeping world-space lighting stationary over rotating `knob-cream.png` instances.
- **Do** preserve AIDA-X's original vivid acid-lime low-poly geometric triangle mosaic (`graphics/background.svg` / `plates/lime-triangle-baffle.png`) inside the upper amp-head baffle alongside centered `AX / AIDA DSP / AI CRAFTED TONE` branding.
- **Do** bind every control range, default, unit, enum label, 60 fps `MeterReading`, and `ModelInputSize` state strictly to `aidadx_core::pipeline` (`PARAMETERS`, `EngineOutputs`, `MeterBallistics`).
- **Do** map the bottom `FINE-TUNE` bar exclusively to AIDA-X's 7 real core trim parameters (`EQBYPASS`, `DCBLOCKER`, `BFREQ`, `MFREQ`, `MIDQ`, `TFREQ`, `ANTIALIASING` showing `"Off"` at `0.0`).
- **Do** reflow compact portrait screens (`<= 860px` / iPhone AUv3) into the stacked single-column touch layout (`>= 44×44 pt` hit targets) rather than shrinking the `16:9` desktop stage.
- **Do** keep the 6 signal-chain block identity colors synchronized 1:1 across Desktop (`egui`), WebAssembly, iOS (`SwiftUI`), and MOD Dwarf hardware RGB LEDs:
  - `GATE`: `#F5A623` (Amber / Dwarf `YELLOW`)
  - `AMP`: `#9EF902` (Acid-Lime / Dwarf `GREEN`)
  - `EQ`: `#F04E4E` (Crimson / Dwarf `RED`)
  - `CAB`: `#E8DFC8` (Silkscreen / Dwarf `WHITE`)
  - `DELAY`: `#7CE8FF` (Cyan / Dwarf `CYAN`)
  - `REVERB`: `#C77DFF` (Purple-Magenta / Dwarf `MAGENTA`)

### Don't:
- **Don't** render a perforated hex/diamond speaker mesh or glowing vacuum-tube window in place of AIDA-X's acid-lime triangle-mosaic upper baffle.
- **Don't** reintroduce the legacy C++ inverted-purple outer window border, bundle legacy low-res `graphics/png/*` pedal bitmaps, or bake heavy one-sided shadows directly into rotating knob textures without world-space lighting separation.
- **Don't** invent non-existent DSP pedals or effects (`NOISE GATE`, `OVERDRIVE`, `REVERB`) in UI labels, tickets, or documentation.
- **Don't** embed `egui` inside iOS AUv3; iOS uses native `SwiftUI` (`UIHostingController` in `AUViewController`) backed by `DESIGN.md` tokens, the 7 HiDPI hardware plates, and the `aidadx_core::pipeline` C-ABI.
