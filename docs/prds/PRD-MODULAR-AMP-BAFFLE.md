# PRD — Modular Amp Head Baffle & Dynamic Branding Architecture

**Status:** Approved for Implementation (Phase 1: iOS/iPad SwiftUI · Phase 2: Desktop `aidadx_ui`)  
**Scope:** `ios/AidaX/Shared/UI/` (`AidaTheme.swift`, `AidaTouchWidgets.swift`, `AidaLandscapeAmpHeadView.swift`)  
**Related:** `DESIGN.md` (*"The Acid-Lime Boutique Head"*)

---

## 1. Problem Statement

When adapting the AIDA-X Amp Head to full-bleed multi-aspect displays (iPad `1180×820` / `1.44:1`, Desktop `1280×720` / `16:9`, iPhone `844×390` / `2.16:1`), two architectural issues surfaced from coupling the baffle, logo, and cabinet shell in a single raster PNG (`lime-triangle-baffle`):

1. **Detached / Floating Grill Appearance:** Drawing the baffle at `left: 0.03203, width: 0.93594` placed the bright neon-green grille *over* the inner black tolex frame of `amp-head-chassis` without a recessed cavity shadow or piping frame, making the grille look pasted on top of the cabinet rather than physically seated inside it.
2. **Tightly Coupled Raster Branding:** Baking the `AX` monogram into the baffle PNG prevented independent aspect-locking of the logo and blocked future dynamic amp skins (per-model grill cloth themes and dynamic amp/model badges).

---

## 2. Architectural Goal: 3 Decoupled Hardware Layers

Separate the Amp Head's upper grille zone into **three independent, composable layers** that assemble seamlessly into the cabinet cavity and support future dynamic theming:

```
┌──────────────────────────────────────────────────────────┐
│ Layer 1: Amp Head Cabinet Shell (`amp-head-chassis`)     │
│  - Outer black tolex, corner bumpers, leather handle     │
│  - Exact inner grille aperture (`left: 0.044..0.956`)    │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Layer 2: Standalone Baffle (`AidaAmpBaffleView`)   │  │
│  │  - Driven by `AidaBaffleStyle` (default: Acid-Lime │  │
│  │    procedural geometric triangles — zero seams,    │  │
│  │    zero aspect warp at any screen ratio)           │  │
│  │  - 4-sided recessed cabinet depth shadow + inner   │  │
│  │    piping trim seating the grill inside the tolex  │  │
│  │        ┌──────────────────────────────┐            │  │
│  │        │ Layer 3: Standalone Logo     │            │  │
│  │        │ (`AidaAmpBrandingBadge`)     │            │  │
│  │        │ - Aspect-locked vector `AX`  │            │  │
│  │        │ - `AIDA DSP` / subtitle      │            │  │
│  │        │ - Future dynamic model badge │            │  │
│  │        └──────────────────────────────┘            │  │
│  └────────────────────────────────────────────────────┘  │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Lower Bronze Faceplate (5 Bays, 3D Switches, Knobs)│  │
│  └────────────────────────────────────────────────────┘  │
└──────────────────────────────────────────────────────────┘
```

### Layer 1 — Amp Head Cabinet Shell (`amp-head-chassis`)
- Provides the physical outer black tolex enclosure, top leather handle, corner hardware, and lower faceplate framing.
- Defines the **exact recessed inner grille aperture** matching the lower faceplate's horizontal bounds (`x = 0.044 .. 0.956`, `y = topRail .. faceplateTop`) so the left, right, top, and bottom black tolex rails always cleanly frame both the grille and the faceplate on one unified vertical alignment line!

### Layer 2 — Standalone Baffle / Grill Component (`AidaAmpBaffleView`)
- **Interface:** `AidaBaffleStyle` enum (Phase 1 ships `.acidLimeTriangles`, structured for future dynamic styles such as `.vintageTweed`, `.blackBasketweave`, `.brushedCarbon`, or `.custom(primary: Color, secondary: Color)` loaded from `.aidax` rig/model metadata).
- **Canonical Vector Source (`graphics/background.svg`):** Renders the **exact** vertical linear gradient (`#8BF700` → `#CDFF05`) and the **exact 69-polygon seamless `1080×900` pattern** from `graphics/background.svg` via SwiftUI `Canvas` — 100% identical to the original AIDA-X repo with zero raster seams and zero distortion at any aspect ratio.
- **Seamless Cabinet Integration (Recessed Cavity):**
  - Clipped strictly to the inner aperture (`RoundedRectangle(cornerRadius: 4)`).
  - **4-sided inset cabinet shadow** cast by the overhanging black tolex frame (stronger top overhang shadow `~14–22 pt`, side shadows `~10–14 pt`, subtle bottom lip shadow `~8 pt`).
  - **Fine inner piping / bezel trim** (`1 pt` dark inner lip + subtle `0.8 pt` metallic piping highlight) so the grille looks physically recessed *behind* the tolex frame.
  - Responds smoothly to `isGlobalBypassed` (reduced saturation & brightness).

### Layer 3 — Standalone Amp Branding Badge (`AidaAmpBrandingBadge`)
- **Interface:** `AidaBrandingStyle` enum (Phase 1 ships `.aidaDefault`, structured for future dynamic `.modelBadge(title: String, subtitle: String)` driven by active `.aidax` model metadata).
- **Aspect-Locked Vector Rendering:** Uses canonical `AidaAxMonogramShape()` (`744.392 : 331.48` exact ratio) + `AIDA DSP` + `AI CRAFTED TONE`, never stretched or squished at any aspect ratio.
- Subtle embossed/plate shadow grounding the logo naturally onto the grill mesh.

---

## 3. Acceptance Criteria

- [ ] `docs/prds/PRD-MODULAR-AMP-BAFFLE.md` committed as design contract.
- [ ] `AidaBaffleStyle` & `AidaAmpBaffleView` implemented as a standalone reusable SwiftUI component (zero baked logo, zero center seam, zero aspect distortion).
- [ ] `AidaBrandingStyle` & `AidaAmpBrandingBadge` implemented as a standalone reusable SwiftUI component.
- [ ] `baffleStage` horizontal bounds align pixel-for-pixel with the inner bronze faceplate (`left: 0.044, width: 0.912`) and sit recessed *inside* the black tolex cabinet shell with realistic 4-sided inset depth shadows and piping trim.
- [ ] Verified visually on **iPad 10 (`1180×820`)**, **Desktop (`1280×720`)**, and **iPhone 15 (`844×390`)** snapshots + deployed to physical iPad.

