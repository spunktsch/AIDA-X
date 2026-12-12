# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Users
Guitarists, bassists, producers, and mix engineers recording in a DAW (VST3, CLAP, AU, LV2), practicing through the desktop standalone app, or playing live and sketching tones on iPhone and iPad (iOS AUv3 inside hosts such as GarageBand, Logic Pro for iPad, AUM, or Cubasis, plus the iOS standalone app with hardware audio interfaces). They often operate the interface with one hand while holding an instrument, in dimly lit studios, rehearsal rooms, or stages, and need immediate tactile access to core amp controls without menu diving.

## Product Purpose
AIDA-X is an open-source neural guitar amp and cabinet impulse-response player rewritten in Rust (`aidadx_core`, `aidadx_ui`, `aidadx_plugin`, `aidadx_ios`) from the original C++/DPF plugin. It runs real-time GRU/LSTM neural amp captures (`.json`, including snapshot models and models conditioned on 1 or 2 continuous parameters) paired with zero-latency two-stage partitioned FFT cabinet convolution (`.wav` / `.flac`) and a studio tone stack. Success means zero-allocation real-time audio performance paired with an unmistakable amp-head interface whose primary tone and file-loading controls respond immediately on both desktop and touch devices.

## Positioning
True cross-platform open-source neural amp + IR cabinet rig powered by a single zero-allocation Rust DSP pipeline (`aidadx_core::pipeline`), loading existing AIDA-X / RTNeural `.json` captures (including 1- and 2-parameter conditioned models) and `.wav`/`.flac` cabinet IRs identically across desktop DAWs (`egui`/`wgpu`) and native iOS AUv3/Standalone (`SwiftUI`).

## Operating Context
- **Desktop plugin & standalone (`aidadx_ui` + `aidadx_plugin`):** Embedded inside DAW plugin windows (resizable, DPI-scaled) or run standalone with low-latency audio input. Mouse drag, scroll wheel, modifier fine-adjust, and double-click reset to default.
- **iOS AUv3 & standalone (`aidadx_ios`):** Hosted in compact or full-screen AUv3 slots on iPhone and iPad (portrait and landscape) or run standalone with `PlayAndRecord` audio sessions (< 10 ms round-trip target) and `UIDocumentPickerViewController` for loading `.json` models and `.wav`/`.flac` IRs.
- **Signal chain (`aidadx_core::pipeline`):** Input LPF (`ANTIALIASING`) -> Input gain (`INPUT`) -> Pre-EQ (optional) -> Neural amp model (`NETBYPASS`, conditioned `PARAM1`/`PARAM2`) -> 35 Hz DC blocker (`DCBLOCKER`) -> Two-stage cabinet IR convolver (`CABSIMBYPASS`) -> Post-EQ (default) -> Master output (`OUTPUT`) -> 0.25 s click-free global bypass (`GLOBALBYPASS`), flanked by 60 fps input/output peak meters (`MeterIn`, `MeterOut`).

## Capabilities and Constraints
- **Canonical 24-parameter contract (`crates/aidadx_core/src/pipeline/params.rs`):**
  - **Front-plate primary controls (always immediately reachable):** Global Bypass (`PROCESSING`/`BYPASSED`), Input Gain (`-12..+12 dB`), conditioned Model controls `PARAM1` (`0..1`) and `PARAM2` (`0..1`, shown/enabled dynamically via `EngineOutputs::model_input_size()`), EQ Position (`POST`/`PRE`), Mid Filter Type (`PEAK`/`BANDPASS`), Bass (`-8..+8 dB`), Mid (`-8..+8 dB`), Treble (`-8..+8 dB`), Depth (`-8..+8 dB`), Presence (`-8..+8 dB`), Master Output (`-15..+15 dB`), Neural Amp Model slot + bypass (`NETBYPASS`, state key `json`), and Cabinet IR slot + bypass (`CABSIMBYPASS`, state key `cabinet`), plus 60 fps Input and Output peak meters (`EngineOutputs::take_meters()`, `MeterBallistics`).
  - **Fold-out Fine-Tune / Rear-Panel controls:** EQ Bypass (`EQBYPASS`), Bass Frequency (`BFREQ`, `75..600 Hz`, default `305 Hz`), Mid Frequency (`MFREQ`, `150..5000 Hz`, default `750 Hz`), Mid Q (`MIDQ`, `0.2..5.0`, default `0.707`), Treble Frequency (`TFREQ`, `1000..4000 Hz`, default `2000 Hz`), Input Antialiasing LPF (`ANTIALIASING`, `0..100 %`, `"Off"` at `0.0`), and 35 Hz DC Blocker (`DCBLOCKER`).
- **Architectural boundary:** `aidadx_ui` depends strictly on `aidadx_core` (zero `nih_plug` leakage). Parameter metadata, ranges, defaults, units, enum labels, and meter ballistics/hysteresis (`0 / -3 / -6 dB`) must be read directly from `aidadx_core::pipeline` rather than duplicated in UI code.
- **Backward compatibility:** State keys (`json`, `cabinet`), parameter indices (`0..=23`), `.json` neural models, and `.wav`/`.flac` IR files remain 100% compatible with C++/DPF AIDA-X v1.x sessions.

## Brand Commitments
- Retain recognizable AIDA-X brand DNA from the original UI (`AIDA DSP` wordmark, `AX` emblem, `"AI CRAFTED TONE"` tagline, dark chassis paired with signature high-voltage acid-lime `#8BF700`–`#CDFF05` identity and tri-color `#A4F44D` / `#F4F14D` / `#F44D50` peak metering).
- Evolve the form factor decisively away from a flat web-like pedal graphic toward a **physical guitar amp head** aesthetic (authentic head cabinet/chassis architecture, faceplate hierarchy, tactile amp knobs, pilot/power switch presence) without sacrificing one-glance access to every primary control.

## Evidence on Hand
- DSP & parameter source of truth: `crates/aidadx_core/src/pipeline/{params.rs, outputs.rs, meter.rs, loader.rs, graph.rs, engine.rs}`.
- Bundled factory assets: `files/tw40_california_clean_deerinkstudios.json` (default amp model) and `files/V30-P2-audix-i5-deerinkstudios.wav` (default cabinet IR).
- Incumbent C++ UI & SVG/PNG brand marks: `src/aidadsp-ui.cpp`, `src/Widgets.hpp`, `graphics/`, `docs/Screenshot.png`.
- Product requirements & tickets: `docs/PRD.md`, `tickets/ui/backlog/TICKET-006.md`, `tickets/ui/backlog/TICKET-007.md`, `tickets/mobile/backlog/TICKET-011.md`, `tickets/misc/backlog/TICKET-014.md`.
- No fabricated user testimonials, commercial amp trademarks, or unverified latency claims may be introduced.

## Product Principles
1. **Front-plate immediacy:** Every primary amp-shaping knob, bypass toggle, model/IR loader, and I/O level meter stays one gesture away on the main amp face; deeper engineering trim lives in a single revealable Fine-Tune / Rear strip.
2. **Single DSP source of truth:** Every label, range, unit, default value, conditional `PARAM1`/`PARAM2` state, and meter threshold comes from `aidadx_core::pipeline`.
3. **Shared hardware soul, native ergonomics:** Desktop (`egui`/`wgpu`) and iOS (`SwiftUI`) share the same amp-head visual identity and design tokens while respecting mouse precision on desktop and 44 pt touch/AUv3 ergonomics on iOS.
4. **Honest signal-chain literacy:** Visual grouping mirrors how the signal flows—Input & Power -> Neural Preamp/Amp (`PARAM1`/`PARAM2` + Model) -> Tone Stack & Voicing -> Power-Amp Depth/Presence & Cabinet IR -> Master Output & Metering.

## Accessibility & Inclusion
- Minimum `44x44 pt` touch targets with clear inter-control spacing on iOS/iPadOS (`TICKET-011`).
- Numeric dB/Hz/% readouts accompany rotary controls and peak meters (`"-inf dB"` below `-60 dB`) so clipping and parameter states never rely on color alone.
- Double-click (desktop) / double-tap (iOS) resets any control to its canonical `ParamDescriptor::default`; SwiftUI chrome and file/settings sheets support Dynamic Type.
