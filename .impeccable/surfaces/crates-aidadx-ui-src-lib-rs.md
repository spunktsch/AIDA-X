---
version: 1
slug: "crates-aidadx-ui-src-lib-rs"
primary_target: "crates/aidadx_ui/src/lib.rs"
related_targets: ["crates/aidadx_ios/src/lib.rs"]
---

# Surface Brief: AIDA-X Adaptive Amp-Head Interface

- **Scope:** Desktop plugin/standalone (`crates/aidadx_ui`, `egui` + `wgpu`, `960x360` base expanding to `960x452` with Fine-Tune drawer) and iOS AUv3/standalone (`crates/aidadx_ios`, native `SwiftUI` portrait & landscape).
- **Mode:** Operate
- **Audience & Scene:** Guitarists, bassists, and mix engineers adjusting amp tone with one hand while holding an instrument in dimly lit studios or rehearsal spaces.
- **Primary Task:** Dial in neural amp gain/tone, toggle or swap `.json` neural models and `.wav`/`.flac` cabinet IRs, verify I/O headroom without clipping, and optionally trim underlying EQ frequencies, antialiasing, and DC blocking.
- **Constraints:** Bind exclusively to `aidadx_core::pipeline` (`PARAMETERS`, `ParamSnapshot`, `EngineOutputs`, `MeterBallistics`, `FileLoader`); zero `nih_plug` dependency in `aidadx_ui`; minimum `44x44 pt` touch targets on iOS.

## Direction contract

THESIS: Replace the legacy flat, violet-framed pedal card with an unmistakable physical boutique guitar amp head whose primary tone controls, conditional neural `PARAM1`/`PARAM2` knobs, dual Amp/Cab rig slots, and 60 fps tri-color I/O peak meters are all immediately operable on one faceplate, while keeping the 7 advanced DSP trim parameters one click away in a recessed Fine-Tune chassis drawer.

OWN-WORLD: Deep warm obsidian tolex cabinet shell (`#11100E`) with warm piping (`#2E291E`), recessed dark diamond-mesh head grille (`#151811`) housing an anodized high-voltage acid-lime brand plate (`#8BF700` to `#CDFF05`, `AX` cast mark, `AIDA DSP`, `"AI CRAFTED TONE"`) beside dual dark-olive backlit OLED rig bays (`#1A2112`), over a brushed warm-bronze anodized aluminum control faceplate (`#1C170C` -> `#2A220F` -> `#141311`) populated by fluted cream-ivory skirted rotary knobs (`#ECEBE6`), jewel pilot lamp (`#A4F44D`), and machined section dividers.

STORY: The player immediately recognizes AIDA-X's acid-lime signature inside the familiar ergonomics of a real hardware amp head, grabs any primary knob or swaps an amp capture / cabinet IR in one gesture, sees `PARAM1`/`PARAM2` light up automatically when loading a conditioned neural capture, and pops open the Fine-Tune drawer only when surgical EQ-frequency or antialiasing trim is needed.

FIRST VIEWPORT: Full amp-head front elevation filling the window with zero purple outer frame: (1) 36px top chassis telemetry rail with `INPUT` and `OUTPUT` peak LED bars + dB readouts on the left, `FINE-TUNE` drawer toggle in the center-right, and format/version stamp on the right; (2) 136px recessed head grille baffle split between the acid-lime `AX` / `AIDA DSP` anodized nameplate on the left and stacked `AMP MODEL` + `CABINET IR` OLED loader bays with dedicated bypass buttons and `SNAPSHOT`/`1P`/`2P` badge on the right; (3) 188px brushed bronze control faceplate grouped left-to-right into `POWER & INPUT` (jewel pilot + `ON/BYP` switch, `INPUT`), `NEURAL` (`PARAM 1`, `PARAM 2`), `TONE STACK` (`PRE/POST`, `PEAK/BP`, `BASS`, `MID`, `TREBLE`), `POWER AMP` (`DEPTH`, `PRESENCE`), and `MASTER` (`OUTPUT`); on iPhone portrait, restructured into a sticky head crown plus two stacked 44pt+ knob tiers.

FORM: seed: none (pinned) — "ja,am orginal design orientieren. Aber viele näher an einen echten amp head vom look. trotzdem hauptfunktion sofort erreichbrar sein." + confirmed adaptive Desktop (`egui`/`wgpu`) + iOS (`SwiftUI`) frontplate + collapsible Fine-Tune drawer.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
