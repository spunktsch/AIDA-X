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

## Overview

**Creative North Star: "The Acid-Lime Boutique Head"**

AIDA-X translates the unmistakable high-voltage acid-lime and warm dark-bronze identity of the original C++/DPF plugin into the physical architecture of a modern boutique guitar amp head. Rather than floating inside a flat violet window border with an oversized empty header banner, the entire viewport *is* the amp head: a textured obsidian tolex shell framing a top telemetry rail, a recessed woven head baffle with a machined acid-lime brand plate beside dual backlit OLED rig bays, and a brushed warm-bronze anodized control faceplate underneath.

Every decision balances physical amp-head authenticity with one-gesture studio speed. Primary tone-shaping controls—Jewel Power/Bypass, Input Gain, conditional Neural `PARAM 1` and `PARAM 2`, Pre/Post Tone Stack (`BASS`, `MID`, `TREBLE`, `PEAK/BP`), Power-Amp `DEPTH` and `PRESENCE`, Master `OUTPUT`, dual Amp/Cab rig loaders, and 60 fps tri-color I/O peak meters—sit permanently on the main faceplate. The seven engineering trim parameters (`EQBYPASS`, `BFREQ`, `MFREQ`, `MIDQ`, `TFREQ`, `ANTIALIASING`, `DCBLOCKER`) reside in a collapsible Fine-Tune chassis drawer directly below the faceplate so players never hunt through menus or clutter the front panel.

Across desktop (`egui` + `wgpu` in `aidadx_ui`) and native iOS (`SwiftUI` in `aidadx_ios`), visual tokens, hardware metaphors, and `aidadx_core::pipeline` parameter bindings are 100% shared while layout topology adapts natively by size class.

**Key Characteristics:**
- **Full-Bleed Boutique Head Architecture:** Obsidian tolex outer cabinet, recessed diamond-mesh head grille, anodized acid-lime brand plate, and warm brushed-bronze control faceplate—zero decorative violet window wallpaper.
- **Immediate Signal-Chain Faceplate:** Five left-to-right hardware groups (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`) keep all primary controls one drag or tap away.
- **Non-Reflowing Conditional Neural Knobs:** `PARAM 1` and `PARAM 2` (`0.00..1.00`) remain anchored in the `NEURAL` section, lighting up automatically when `EngineOutputs::model_input_size()` reports a 1- or 2-parameter capture and locking cleanly on snapshot models.
- **Flush Dual OLED Rig Bays:** Dedicated `AMP` (`.json`) and `CAB` (`.wav`/`.flac`) loader modules sit inside the upper head baffle with independent illuminated bypass buttons, explicit `LOAD` file-browser buttons, model-conditioning badges, and prev/next preset steppers.
- **Collapsible Fine-Tune Trim Drawer:** Single toggle reveals the 7 secondary `aidadx_core::pipeline` parameters with an illuminated dot indicator whenever any hidden parameter differs from its canonical default.
- **Vector-First HiDPI Rendering:** Procedural vector paths for 9-flute knobs, 270-degree tick scales, machined hex-nut bat switches, multi-stop faceted jewel pilot lamp, meters, and `graphics/*.svg` brand marks guarantee razor-sharp rendering at any Retina/DPI scale without bitmap rotation blur.

## Colors

The palette pairs dark physical amp-cabinet materials (warm obsidian tolex, charcoal grille cloth, brushed dark-bronze aluminum, ivory skirted knobs) with AIDA-X's signature high-voltage acid-lime anodized plate and canonical tri-color studio metering.

### Primary
- **Acid Lime Anodized** (`{colors.acid-lime}`, gradient `{colors.acid-lime-deep}` to `{colors.acid-lime-bright}`): Signature AIDA-X brand plate, active `AMP`/`CAB` rig-bay bypass buttons, active toggle switch tracks, and illuminated `FINE-TUNE` state.
- **Anodized Plate Ink** (`{colors.plate-ink}`): High-contrast deep forest-black engraving ink used exclusively on top of acid-lime anodized plates and active lime buttons (`>= 10:1` contrast).

### Secondary
- **Meter Safe Green** (`{colors.meter-green}`): Peak meter safe operating zone (`< -3 dB`, and recovery `< -6 dB`), active jewel pilot lamp core, and illuminated rotary scale ticks (`MeterColor::Green` in `meter.rs`).
- **Meter Warning Amber-Yellow** (`{colors.meter-yellow}`): Peak meter headroom warning zone (`-3 dB .. 0 dB`, `MeterColor::Yellow` in `meter.rs`).
- **Meter Clip Red** (`{colors.meter-red}`): Peak meter `>= 0 dB` clipping state (`MeterColor::Red` in `meter.rs`, held by hysteresis until signal drops below `-3 dB` / `-6 dB`).

### Neutral
- **Obsidian Tolex Shell** (`{colors.tolex-obsidian}`): Outer amp-head cabinet casing and primary dark frame.
- **Cabinet Piping & Bevel** (`{colors.chassis-piping}`): Warm dark-umber cabinet seam, drawer divider, and outer structural border.
- **Diamond Grille Charcoal** (`{colors.grille-charcoal}`): Recessed upper head baffle behind the brand plate and rig bays.
- **Backlit OLED Olive** (`{colors.oled-olive}`): Recessed readout background for the `AMP` and `CAB` file-loader slots.
- **Brushed Bronze Faceplate Ramp** (`{colors.faceplate-bronze-dark}` -> `{colors.faceplate-bronze-warm}` -> `{colors.faceplate-charcoal}`): Horizontal warm metallic gradient across the control faceplate, preserving the original C++ faceplate warmth (`rgb(28,23,12)` -> `rgb(42,34,15)` -> `rgb(19,19,19)`).
- **Recessed Chassis Trim** (`{colors.chassis-trim}`): Top telemetry meter housings and collapsible Fine-Tune rear-trim drawer surface.
- **Fluted Ivory Knob Cap** (`{colors.knob-ivory}`): Classic off-white 9-flute rotary amp knob body (`{colors.knob-locked}` when a conditional `PARAM 1`/`PARAM 2` slot is inactive).
- **Silkscreen Ivory** (`{colors.silkscreen-ivory}`): Primary faceplate knob labels and active switch states (`>= 11:1` contrast on bronze faceplate).
- **Engraved Brass Label** (`{colors.silkscreen-brass}`): Faceplate section headers (`INPUT`, `NEURAL`, `TONE STACK`, `POWER`, `MASTER`).
- **Muted Chassis Legend** (`{colors.silkscreen-muted}`): Inactive switch poles, locked knob captions, and version metadata (`>= 4.8:1` contrast on dark chassis surfaces).

### Named Rules
**The No-Purple-Frame Rule.** Never render the legacy C++ inverted-lime violet outer window border. The obsidian tolex cabinet shell (`{colors.tolex-obsidian}`) forms the outer edge of the plugin window and iOS card.

**The Single-Source Meter Rule.** Meter bar colors must use `{colors.meter-green}`, `{colors.meter-yellow}`, and `{colors.meter-red}` driven strictly by `aidadx_core::pipeline::MeterBallistics` (`0 / -3 / -6 dB` hysteresis), never ad-hoc UI thresholds.

**The Warm-Metal Neutral Rule.** Secondary text and borders on the faceplate are tinted warm brass/ivory (`{colors.silkscreen-brass}`, `{colors.chassis-piping}`), never cold blue-slate gray.

## Typography

**Display & Faceplate Silkscreen Font:** Barlow Condensed (`graphics/fonts/barlow-condensed-700-latin.woff2` / `800`, fallback `SF Pro Display, system-ui`) alongside vector `AX` (`graphics/ax.svg`)
**Body Font:** SF Pro / System UI Sans (`system-ui, -apple-system, Segoe UI, sans-serif`)
**Label/Mono Font:** JetBrains Mono (`graphics/fonts/jetbrains-mono-500-latin.woff2`) / SF Mono (`ui-monospace`, `tabular-nums`)

**Character:** Silkscreened industrial amp-faceplate legibility (`Barlow Condensed` uppercase) meets precision studio telemetry (`JetBrains Mono` / `SF Mono` zero-jitter tabular numerals reserved strictly for numeric readouts and filenames—never used decoratively on version stamps).

### Hierarchy
- **Display** (`800`, `1.25rem` / `20px`, line-height `1.1`, tracking `0.04em`): `AIDA DSP` headplate emblem text alongside `ax.svg`.
- **Headline** (`700`, `0.875rem` / `14px`, line-height `1.2`, tracking `0.14em`, uppercase): `"AI CRAFTED TONE"` engraving on the anodized brand plate.
- **Title** (`700`, `0.75rem` / `12px`, line-height `1.2`, tracking `0.12em`, uppercase): Silkscreened faceplate section headers (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`).
- **Body** (`500`, `0.875rem` / `14px`, line-height `1.4`): Native iOS sheet rows, file-picker lists, and standalone audio settings.
- **Label** (`700`, `0.75rem` / `12px`, line-height `1.15`, tracking `0.06em`, uppercase, single-line `nowrap`): Rotary knob names (`INPUT`, `PARAM 1`, `BASS`, `OUTPUT`), toggle pole labels (`ON`/`BYP`, `PRE`/`POST`, `BP`/`PEAK`), and top-rail format stamp.
- **Mono** (`500`, `0.75rem` / `12px`, line-height `1.2`, `font-variant-numeric: tabular-nums`): Live parameter value readouts (`+0.0 dB`, `0.55`, `750 Hz`, `Off`), 60 fps peak meter dB readouts (`-12.3 dB`, `-inf dB`), and `.json`/`.wav`/`.flac` filenames.

### Named Rules
**The Tabular Telemetry Rule.** Every numeric readout (knob values, Hz/Q trims, meter dB values) must enforce `tabular-nums` monospace rendering so dragging a knob or animating a 60 fps meter never shifts surrounding layout by even 1 pixel. Monospace is never used as decoration on non-data chrome.

**The Single-Line Silkscreen Rule.** Faceplate knob labels and status badges are concise uppercase hardware names (`12px` minimum) that never wrap onto two lines.

## Layout

### Desktop Plugin & Standalone (`egui` + `wgpu`, `TICKET-006`)
- **Base Dimensions:** `960 × 360 px` logical size (`1.0x`–`3.0x` DPI scaling via `egui::Context::pixels_per_point()`, minimum resizable floor `920 × 340 px`, proportional scaling above `960 px`). Opening the `FINE-TUNE` drawer expands logical height cleanly to `960 × 452 px` (`+92 px`).
- **Four Vertical Amp-Head Zones:**
  1. **Top Telemetry Rail (`36 px`):** Left-aligned `IN` and `OUT` peak meters (`168 px` each, `10 px` gap); right-aligned `FINE-TUNE` toggle button (with active modification dot) and format/version stamp (`AIDA-X <Format> v<Version>`).
  2. **Recessed Head Grille Baffle (`124 px`):** `12-column` split (`4 : 8`). Left `4` columns hold the anodized acid-lime `AX` / `AIDA DSP` brand plate (dimming subtly when `GLOBALBYPASS` is active); right `8` columns stack the `AMP` (`.json`) and `CAB` (`.wav`/`.flac`) OLED rig bays (`44 px` height each, `8 px` vertical gap).
  3. **Brushed Bronze Control Faceplate (`176 px`):** Five horizontal signal-flow sections separated by `2 px` machined vertical dividers (`#3B3220`):
     - `POWER & INPUT`: Faceted Jewel Pilot Lamp + Bat Power/Bypass switch (`GLOBALBYPASS`) + `INPUT` knob (`INLEVEL`).
     - `NEURAL`: `PARAM 1` + `PARAM 2` knobs (`0.00..1.00`, dynamically unlocked/locked via `ModelInputSize`).
     - `TONE STACK`: `PRE/POST` (`EQPOS`) + `BP/PEAK` (`MTYPE`) hex-nut bat switches + `BASS`, `MID`, `TREBLE` knobs.
     - `POWER AMP`: `DEPTH` + `PRESENCE` knobs.
     - `MASTER`: `OUTPUT` knob (`OUTLEVEL`).
  4. **Collapsible Fine-Tune Chassis Drawer (`92 px` when open):** Left side houses `EQ SECTION` (`EQBYPASS`) and `DC BLOCKER (35 HZ)` (`DCBLOCKER`) toggles; right side aligns five `48 px` trim knobs (`BASS HZ`, `MID HZ`, `MID Q`, `TREBLE HZ`, `ANTIALIAS`).

### iOS AUv3 & Standalone (`SwiftUI`, `TICKET-011`)
Structure switches by SwiftUI `horizontalSizeClass` and viewport aspect ratio—never by uniformly shrinking the 960 px desktop layout:
- **Regular / Wide (`iPad` & `iPhone Landscape`):** Uses the full horizontal 4-zone Amp-Head elevation with `>= 44×44 pt` touch hitboxes and safe-area padding.
- **Compact Portrait (`iPhone Portrait` & narrow AUv3 slots):** Restructures into a single-screen vertical amp-head stack with top safe-area clearance (`>= 20 pt`) and zero horizontal scrolling:
  1. **Safe-Area Top Action Row:** `44 pt` `AMP ON / BYPASSED` faceted-jewel pill button on the left, `44 pt` `FINE-TUNE` button on the right.
  2. **2-Column Telemetry Row:** Side-by-side `IN` and `OUT` peak meters.
  3. **Compact Grille & Two-Row Rig Stack:** Compact acid-lime `AX · AI CRAFTED TONE · AUv3` plate above two-row `AMP` and `CAB` OLED loader modules: Row 1 holds `>= 44×44 pt` `AMP`/`CAB` bypass, `LOAD` (`UIDocumentPickerViewController`), `<`, and `>` buttons with `8 pt` spacing; Row 2 displays the full untruncated `.json`/`.wav`/`.flac` filename alongside the single-line `SNAPSHOT`/`1-PARAM`/`2-PARAM` or `2-STAGE IR` badge.
  4. **Faceplate Tier 1 (`INPUT & NEURAL / MASTER`):** 4-column knob row (`INPUT`, `PARAM 1`, `PARAM 2`, `OUTPUT`, each `>= 60×76 pt` touch target).
  5. **Faceplate Tier 2 (`TONE STACK & POWER AMP`):** Header with `44 pt` `EQ: POST/PRE` and `MID: PEAK/BP` pill toggles, 3-column `BASS / MID / TREBLE` row, and 2-column `DEPTH / PRESENCE` row.
  6. **Fine-Tune Presentation:** Inline drawer (`>= 44 pt` toggle pills) when vertical space permits, or native SwiftUI `.sheet` with `.presentationDetents([.medium])` in height-constrained AUv3 slots, supporting Dynamic Type (`SF Pro`).

## Elevation & Depth

Depth comes from physical recessing and directional top-lit hardware bevels rather than floating web cards or neon glow halos. The outer tolex shell casts one grounded drop shadow; inside it, the grille cloth and OLED rig bays sit *recessed* behind inset shadows while the anodized lime brand plate, hex-nut bat levers, and fluted knob caps project forward with crisp top-edge specular highlights.

### Shadow Vocabulary
- **Cabinet Shell Elevation** (`0 24px 52px rgba(0, 0, 0, 0.65), inset 0 1px 0 rgba(255, 250, 230, 0.14)`): Outer amp-head enclosure depth and top tolex piping catch-light.
- **Grille Chamber Recess** (`inset 0 6px 16px rgba(0, 0, 0, 0.84)`): Sinks the diamond-mesh cloth behind the cabinet bezel so the acid-lime plate visibly sits mounted on top of the mesh.
- **Anodized Plate Mount** (`0 6px 16px rgba(0, 0, 0, 0.52), inset 0 1px 0 rgba(255, 255, 255, 0.58)`): Gives the acid-lime nameplate real 3 mm machined aluminum thickness.
- **OLED Bay Inset** (`inset 0 2px 6px rgba(0, 0, 0, 0.86)`): Sets the file-loader displays flush behind the grille bezel.
- **Jewel Pilot Lamp Lit** (`0 2px 9px rgba(164, 244, 77, 0.68)`): Reserved strictly for the faceted power-indicator jewel when `GLOBALBYPASS` is `PROCESSING`.

### Named Rules
**The Jewel-Only Glow Rule.** Only the faceted power pilot jewel carries an emissive light bloom. Buttons, text, borders, and meters never use decorative neon `box-shadow` halos.

## Shapes

- **Outer Tolex Cabinet:** `16px` outer corner radius (`28px` concentric with device bezel on iPhone portrait standalone) with `12px` inner chassis cutout (`concentric` corner nesting).
- **9-Flute Skirted Amp Knob:** Preserves AIDA-X's canonical 9-scallop rotary silhouette (`graphics/knob.svg`), mounted over a circular dark anodized skirt collar (`22px` radius at `62px` widget size) with an inlaid dark pointer line sweeping `-135°` to `+135°` (`270°` total arc) surrounded by `11` radial tick marks (major ticks at `0%`, `50%`, `100%`).
- **Hex-Nut Metal Bat Toggle Switches:** Physical hexagonal mounting nut + knurled collar bushing (`28 × 42 px` vector hardware assembly) with a tapered metallic bat lever tilting upward or downward—never flat web pill toggles on the faceplate.
- **Faceted Pilot Jewel:** Octagonal dark bezel framing a multi-stop radial-refracted internal facet polygon (`#F6FFD1` -> `#B8FF2E` -> `#4D8E08` lit; `#514D43` -> `#15130F` unlit).
- **OLED Rig Bays & Meter Housings:** Tight `6px`–`8px` machined instrument radii (`{rounded.sm}` / `{rounded.md}`).

## Components

### Buttons
- **Bypass Pill (`AMP` / `CAB`):** `{rounded.sm}` (`6px`, `34px` desktop / `44pt` iOS), `{colors.acid-lime}` fill with `{colors.plate-ink}` icon + bold label when active; `{colors.chassis-trim}` fill with `{colors.silkscreen-muted}` when bypassed. Clicking toggles `NETBYPASS` / `CABSIMBYPASS` directly without opening the file dialog.
- **Explicit File-Load Trigger (`LOAD`):** `{rounded.sm}` (`6px`, `34px` desktop / `44pt` iOS), `#1D2614` background with `#364724` border, folder icon + `LOAD` label; opens the native OS file browser / `UIDocumentPickerViewController` directly (distinct from `<` / `>` preset stepping).
- **Chassis Utility Button (`FINE-TUNE`):** `{rounded.sm}` (`6px`), `34px` height desktop / `44pt` iOS, `{colors.chassis-trim}` background with `1px` `#3C3526` border; inverts to `{colors.acid-lime}` fill when the drawer is open and displays an `8px` lime indicator dot whenever any trim parameter is non-default.

### Cards / Containers
- **Anodized Brand Plate:** `{rounded.md}` (`8px`), vertical linear gradient (`#98F902` -> `#C8FB05` -> `#89EF00`), carries vector `ax.svg`, `"AI CRAFTED TONE"`, and `"AIDA DSP · NEURAL HEAD"`.
- **Faceplate Section Group:** Top uppercase `{typography.title}` header in `{colors.silkscreen-brass}` (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`) underlined by a `1px` `#3A311E` rule, separated horizontally from neighboring groups by a `2px` `#3B3220` vertical divider bar.

### Inputs / Fields
- **Hex-Nut Bat Toggle Switch (`AidaPluginSwitch`):** Displays both pole labels simultaneously (`PRE` / `POST`, `BP` / `PEAK`, `ON` / `BYP`) above/below the tilting metallic bat handle. Active pole highlights in `{colors.acid-lime-bright}`; single click/tap wraps `begin_edit` -> `set_value` -> `end_edit`.

### Navigation
- **Zero Multi-Page Tab Maze:** All performance happens on one screen. Secondary DSP trims use the single inline `FINE-TUNE` drawer (desktop) or `.medium`-detent native SwiftUI sheet (compact iOS); file selection uses the explicit `LOAD` button (OS native file dialog / `UIDocumentPickerViewController`) plus inline `<` `>` preset steppers.

### Fluted Amp Knob & Scale (`AidaKnob`)
- **Geometry & States:** Vector 9-flute cap (`{colors.knob-ivory}`) rotating `-135°..+135°`; radial ticks up to the current normalized value illuminate in `{colors.meter-green}`. Always displays a persistent single-line `{typography.mono}` value readout underneath (`+0.0 dB`, canonical `0.00..1.00` for `PARAM 1`/`PARAM 2`, `Off` for `ANTIALIASING == 0.0`, `LOCKED` in `{colors.silkscreen-muted}` when `ModelInputSize` disables `PARAM 1` or `PARAM 2`).
- **Interaction Contract:** Vertical drag (`ns-resize`), scroll wheel, `Shift`-drag fine precision (`0.2x` sensitivity), and double-click / double-tap reset to `ParamDescriptor::default`, bracketed by host automation gesture callbacks.

### OLED Rig Loader Bay (`AidaOledRigBay`)
- **Structure:** Composite horizontal module (`44px` desktop; two-row `44pt`-button module on iOS Portrait so filenames never clip) containing: (1) independent `AMP` or `CAB` bypass button with vector `ax-amp.svg` / `ax-cab.svg` icon, (2) clickable monospace filename (`tw40_california_clean_deerinkstudios.json`), (3) live single-line metadata badge (`SNAPSHOT` / `1-PARAM` / `2-PARAM` from `EngineOutputs::model_input_size()`, or `2-STAGE IR`), (4) explicit `LOAD` folder button, and (5) `<` / `>` sibling-file steppers (`>= 44×44 pt` on iOS). When bypassed, the filename dims and strikes through.

### Tri-Color Peak Meter (`AidaMeter`)
- **Structure:** Recessed `{colors.chassis-trim}` housing (`IN` and `OUT`) with horizontal fill bar (`#0B0A08` trough) and right-aligned `58px` tabular monospace dB readout (`"-inf dB"` when `filtered_db <= -60.0`). Bar width uses `aidadx_core::pipeline::normalized_level(filtered_db)` and color uses `MeterReading.color` at `60 fps` (`EngineOutputs::take_meters()`).

## Do's and Don'ts

### Do:
- **Do** read every parameter name, min/max range, default reset value, unit, enum label, and `ModelInputSize` state directly from `aidadx_core::pipeline::PARAMETERS` and `EngineOutputs`.
- **Do** keep `PARAM 1` and `PARAM 2` anchored in the `NEURAL` faceplate group in a dimmed `LOCKED` state on snapshot models rather than dynamically reflowing or shifting the Tone Stack knobs.
- **Do** render knobs, 270-degree scales, switches, meters, and `graphics/*.svg` brand marks as crisp vector geometry (`egui::Painter` / SwiftUI `Canvas` & `Shape`) so rotation and HiDPI scaling never blur.
- **Do** restructure the iOS layout into the two-tier vertical faceplate stack on compact portrait widths (`>= 44×44 pt` touch targets) instead of scaling down the wide desktop panel.

### Don't:
- **Don't** reintroduce the legacy inverted-purple outer window gradient or raster `knob.png` / `scale.png` bitmap rotation.
- **Don't** hard-code parameter ranges, default values, or meter dB thresholds inside `aidadx_ui` or Swift views.
- **Don't** hide primary amp knobs (`INPUT`, `PARAM 1/2`, `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE`, `OUTPUT`) or Amp/Cab slots inside tabs or sub-pages.
- **Don't** embed `egui` inside iOS AUv3; iOS uses native `SwiftUI` (`UIHostingController` in `AUViewController`) backed by the same `DESIGN.md` tokens and `aidadx_core::pipeline` C-ABI.
