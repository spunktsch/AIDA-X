---
version: 1
slug: "crates-aidadx-ui-src-lib-rs"
primary_target: "crates/aidadx_ui/src/lib.rs"
related_targets: ["crates/aidadx_ios/src/lib.rs","docs/ui-preview/index.html"]
---

# Surface Brief: AIDA-X Boutique Amp-Head Interface (Comp 3 Approved)

- **Approved Comp:** `.impeccable/mocks/comp-3.png` (`1344x756`, 16:9)
- **Scope:** Desktop plugin/standalone (`crates/aidadx_ui`, `egui` + `wgpu`), visual reference build (`docs/ui-preview/index.html`), and adaptive native iOS AUv3/standalone (`crates/aidadx_ios`, `SwiftUI`).
- **Mode:** Operate
- **Parts of the comp not to literalize into DSP claims:** Bottom-bar image-model placeholders (`NOISE GATE`, `OVERDRIVE`, `REVERB`) and top-bar `48 kHz / 64 spl / CPU` decorative readouts map in production strictly to AIDA-X's real 7 Fine-Tune engine parameters (`EQBYPASS`, `BASSFREQ`, `MIDFREQ`, `MIDQ`, `TREBLEFREQ`, `ANTIALIASING`, `DCBLOCKER`) and real host format metadata (`aidadx_core::pipeline`).

## Direction contract

THESIS: Frame AIDA-X as a photorealistic Neural-DSP-grade studio guitar amplifier head centered on a dark studio stage, combining a top signal-chain & file-loader utility bar with a physical black-tolex head cabinet whose upper baffle showcases AIDA-X's iconic vivid acid-lime low-poly triangle mosaic and `AX` emblem above a 5-section warm-bronze control faceplate.

OWN-WORLD: Deep studio charcoal-obsidian surround (`#0E0D0B`), slim dark top/bottom studio utility bars (`#161513`), sculpted black textured tolex amp-head cabinet with top leather carry handle and corner protectors (`#141311`), recessed vivid acid-lime triangle-mosaic head baffle (`#8BF700` to `#CDFF05` with dark edge vignette and `#122607` `AX · AIDA DSP · AI CRAFTED TONE` centerpiece), and a brushed warm-bronze faceplate (`#1C170C` -> `#2A220F`) with emerald jewel pilot lamp (`#A4F44D`), 3D chrome bat toggles, and 9 cream-ivory fluted knobs (`#ECEBE6`).

STORY: A guitarist opens AIDA-X and immediately sees both the complete signal flow (`IN -> NEURAL AMP -> TONE EQ -> CAB IR -> OUT` plus active `.json` model and `.wav` IR selectors at the top) and a tactile physical amp head whose primary knobs (`INPUT`, `PARAM 1`, `PARAM 2`, `BASS`, `MID`, `TREBLE`, `DEPTH`, `PRESENCE`, `OUTPUT`) and voicing switches respond in one gesture, with fine-tune controls tucked into the bottom studio bar.

FIRST VIEWPORT: Full `16:9` plugin stage: (1) top header bar with `AIDA-X NEURAL GUITAR AMP` wordmark on left, `.json` model selector (`tw40_california_clean.json`) and `.wav` IR selector (`V30-P2-audix-i5.wav`) with `<`/`>` steppers, and utility status on right; (2) centered interactive signal-chain node strip (`IN -12.4 dB -> NEURAL AMP -> TONE EQ -> CAB IR -> OUT -11.2 dB`); (3) centerpiece black-tolex amp head with top handle, upper acid-lime triangle-mosaic `AX / AIDA DSP / AI CRAFTED TONE` baffle, lower 5-section brushed-bronze faceplate (`POWER & INPUT`, `NEURAL`, `TONE STACK`, `POWER AMP`, `MASTER`) holding jewel pilot + 3 chrome bat switches + 9 cream fluted knobs, and bottom-right cast `AIDA-X` badge; (4) slim bottom `FINE-TUNE` trim bar.

FORM: seed: none (pinned) — "redesign the main ui amp head. comp first. nutze die original farben und orientiere dich an echten amp head wie bei neuraldsp." + "1. comp3 2. mir gefällt alles. Bis auf den gitter look. Den möchte ich durch das pattern aus dem original ersetzen. größen und alles andere bleibt genau so."

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
